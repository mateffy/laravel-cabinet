<?php

namespace Cabinet;

use BackedEnum;
use Cabinet\Actions\BuiltIn;
use Cabinet\Actions\ServerAction;
use Cabinet\Attributes\Variant as VariantAttribute;
use Cabinet\Connectors\Connector;
use Cabinet\Exceptions\UnknownConnector;
use Cabinet\Exceptions\UnknownSource;
use Cabinet\Exceptions\UnknownUrl;
use Cabinet\Exceptions\UnknownVariant;
use Cabinet\Models\Entry;
use Cabinet\Sources\Source;
use Cabinet\Support\Enums;
use Cabinet\Support\FixedFolder;
use Cabinet\Support\Mount;
use Cabinet\Transformers\Transformer;
use Closure;
use Illuminate\Contracts\Auth\Authenticatable;
use Illuminate\Database\Eloquent\Relations\Relation;
use Illuminate\Support\Facades\Route;
use InvalidArgumentException;

/**
 * Everything the app registers: variants, models, fixed folders, sources, the transformer, the
 * authorizer, server actions and escape hatches. A singleton; use it through the facade
 * `Cabinet\Facades\Cabinet`.
 */
final class Cabinet
{
    /** The schema version of this package (section 4.1 of the specification). */
    public const SCHEMA_VERSION = 2;

    /** @var array<string, Spec> */
    private array $variants = [];

    /** @var list<Mount> */
    private array $mounts = [];

    /** @var list<class-string> */
    private array $models = [];

    /** @var array<string, Source> */
    private array $sources = [];

    /** @var array<string, Connector> */
    private array $connectors = [];

    private ?Transformer $transformer = null;

    private Closure|Authorizer|null $authorizer = null;

    /** @var array<string, ServerAction> */
    private array $actions = [];

    private ?Closure $layout = null;

    private ?Closure $kind = null;

    private ?Closure $extra = null;

    private ?Closure $tenantPrefix = null;

    /** @var list<string> */
    private array $invalidBases = [];

    public function __construct()
    {
        $this->source(new Sources\Disk);
        $this->source(new Sources\Record);
        foreach (BuiltIn::actions() as $action) {
            $this->action($action);
        }
    }

    // Registration.

    /**
     * The image variants of the app: one enum of `Variants`, defined once.
     *
     * @param  class-string<Variants>  $enum
     */
    public function variants(string $enum): self
    {
        if (! is_subclass_of($enum, BackedEnum::class)) {
            throw new InvalidArgumentException("`{$enum}` is not a backed enum");
        }
        $this->variants = [];
        foreach ($enum::cases() as $case) {
            $attribute = Enums::attribute($case, VariantAttribute::class);
            $this->variants[(string) $case->value] = $attribute?->spec() ?? Spec::original();
        }

        return $this;
    }

    /** A variant by name, with its spec, for code that does not use an enum. */
    public function variant(string $name, Spec $spec): self
    {
        $this->variants[$name] = $spec;

        return $this;
    }

    /**
     * A model of the app: its folders when it implements `HasFolder`, its references when it
     * implements `HasReferences`, and its records when it implements `Placeable`.
     *
     * @param  class-string  $class
     */
    public function model(string $class): self
    {
        if (! in_array($class, $this->models, true)) {
            $this->models[] = $class;
        }
        if (is_subclass_of($class, HasFolder::class)) {
            $base = defined("{$class}::BASE") ? (string) constant("{$class}::BASE") : null;
            if ($base === null) {
                $this->invalidBases[] = "the model `{$class}` has folders, but no constant `BASE`";

                return $this;
            }
            $folders = defined("{$class}::FOLDERS") ? constant("{$class}::FOLDERS") : null;
            $this->mounts[] = new Mount($this->basePath($base), $folders === null ? [] : self::fixedFolders($folders), $class);
        }

        return $this;
    }

    /**
     * Fixed folders at `base`, for a part of the app rather than a model, such as `shared`. `""`
     * puts them at the root.
     *
     * @param  class-string<Folders>  $enum
     */
    public function fixed(string $enum, string $base = ''): self
    {
        $this->mounts[] = new Mount($this->basePath($base), self::fixedFolders($enum));

        return $this;
    }

    /** A source of entries. A source with the same name replaces the earlier one. */
    public function source(Source $source): self
    {
        $this->sources[$source->name()] = $source;

        return $this;
    }

    /** A connector of external systems. A connector with the same name replaces the earlier one. */
    public function connector(Connector $connector): self
    {
        $this->connectors[$connector->name()] = $connector;

        return $this;
    }

    /** The transformer that makes image variants, or `null` for none: then a variant is the original. */
    public function transformer(?Transformer $transformer): self
    {
        $this->transformer = $transformer;

        return $this;
    }

    /**
     * Who may use the HTTP API: `fn (?User $user, Action $action, Target $target): bool`.
     * Required when the API is on.
     */
    public function authorize(Closure|Authorizer $authorizer): self
    {
        $this->authorizer = $authorizer;

        return $this;
    }

    /** A server action for the context menu. An action with the same name replaces the earlier one. */
    public function action(ServerAction $action): self
    {
        $this->actions[$action->name] = $action;

        return $this;
    }

    /** Removes a server action, such as the built-in `delete`. */
    public function removeAction(string $name): self
    {
        unset($this->actions[$name]);

        return $this;
    }

    /**
     * Another storage layout for new files: `fn (Entry $entry, string $file): string` gives the
     * path on the disk. `$file` is `original.{ext}` or `{variant}.{ext}`.
     */
    public function layoutUsing(?Closure $layout): self
    {
        $this->layout = $layout;

        return $this;
    }

    /** Another kind detection for files: `fn (string $mime, string $name): Kind`. */
    public function kindUsing(?Closure $kind): self
    {
        $this->kind = $kind;

        return $this;
    }

    /** Extra fields in the JSON of entries: `fn (Entry $entry): array`. */
    public function extraUsing(?Closure $extra): self
    {
        $this->extra = $extra;

        return $this;
    }

    /** The prefix of stored files for the current tenant, such as `tenants/acme`: `fn (): ?string`. */
    public function tenantPrefixUsing(?Closure $prefix): self
    {
        $this->tenantPrefix = $prefix;

        return $this;
    }

    /**
     * Registers the HTTP API for apps that set `CABINET_ROUTES=false`, inside a route group of
     * their own with their own middleware.
     */
    public static function routes(?string $prefix = null): void
    {
        $prefix ??= (string) config('cabinet.prefix', '/cabinet');
        Route::prefix($prefix)->group(function () {
            Http\Routes::register();
        });
    }

    // Lookups.

    /** @return array<string, Spec> */
    public function variantSpecs(): array
    {
        return $this->variants;
    }

    public function spec(BackedEnum|string $variant): Spec
    {
        $name = $variant instanceof BackedEnum ? (string) $variant->value : $variant;

        return $this->variants[$name] ?? throw new UnknownVariant($name);
    }

    public function sourceNamed(string $name): Source
    {
        return $this->sources[$name] ?? throw new UnknownSource($name);
    }

    public function connectorNamed(string $name): Connector
    {
        return $this->connectors[$name] ?? throw new UnknownConnector($name);
    }

    /** @return array<string, Connector> */
    public function connectors(): array
    {
        return $this->connectors;
    }

    /** @return array<string, Source> */
    public function sources(): array
    {
        return $this->sources;
    }

    /**
     * The first source that recognizes `url`, and the ID it reads. `link` comes last.
     *
     * @return array{0: Source, 1: string}
     */
    public function sourceForUrl(string $url): array
    {
        $ordered = array_merge(
            array_filter($this->sources, fn (Source $source) => $source->name() !== Sources\Link::NAME),
            array_filter($this->sources, fn (Source $source) => $source->name() === Sources\Link::NAME),
        );
        foreach ($ordered as $source) {
            $id = $source->parse($url);
            if ($id !== null) {
                return [$source, $id];
            }
        }

        throw new UnknownUrl($url);
    }

    public function transformerInstance(): ?Transformer
    {
        return $this->transformer;
    }

    public function hasAuthorizer(): bool
    {
        return $this->authorizer !== null;
    }

    public function allows(?Authenticatable $user, Action $action, Target $target): bool
    {
        return match (true) {
            $this->authorizer === null => false,
            $this->authorizer instanceof Authorizer => $this->authorizer->authorize($user, $action, $target),
            default => (bool) ($this->authorizer)($user, $action, $target),
        };
    }

    /** @return array<string, ServerAction> */
    public function actions(): array
    {
        return $this->actions;
    }

    public function serverAction(string $name): ?ServerAction
    {
        return $this->actions[$name] ?? null;
    }

    /** @return list<Mount> */
    public function mounts(): array
    {
        return $this->mounts;
    }

    /** @return list<class-string> */
    public function models(): array
    {
        return $this->models;
    }

    public function kindOf(string $mime, string $name): Kind
    {
        return $this->kind === null ? Kind::ofFile($mime, $name) : ($this->kind)($mime, $name);
    }

    public function extraOf(Entry $entry): array
    {
        return $this->extra === null ? [] : (array) ($this->extra)($entry);
    }

    public function layout(): ?Closure
    {
        return $this->layout;
    }

    public function tenantPrefix(): ?string
    {
        $prefix = $this->tenantPrefix === null ? null : ($this->tenantPrefix)();

        return $prefix === null || trim($prefix, '/') === '' ? null : trim($prefix, '/');
    }

    public function structure(): Structure
    {
        return new Structure($this->mounts);
    }

    /**
     * The problems with what was registered, for the boot check. As the Rust reference
     * `Registry::problems`, with the checks of the PHP package added.
     *
     * @return list<string>
     */
    public function problems(): array
    {
        $problems = $this->invalidBases;
        foreach ($this->connectors as $name => $connector) {
            if ($name === '' || strlen($name) > 32) {
                $problems[] = 'the connector `'.$connector::class."` has the name `{$name}`; a connector name is 1 to 32 characters";
            }
        }
        foreach ($this->mounts as $mount) {
            $seen = [];
            foreach ($mount->folders as $folder) {
                if (FolderPath::segmentProblem($folder->segment) !== null || str_contains($folder->segment, '/')) {
                    $problems[] = "the fixed folder `{$folder->segment}` in `{$mount->base}` isn't a valid name";
                }
                if (in_array($folder->segment, $seen, true)) {
                    $problems[] = "`{$mount->base}` has two fixed folders named `{$folder->segment}`";
                }
                $seen[] = $folder->segment;
                foreach ($folder->rules->variants as $variant) {
                    if (! isset($this->variants[$variant])) {
                        $problems[] = "the fixed folder `{$mount->base}/{$folder->segment}` uses the variant `{$variant}`, which isn't registered; register your enum with `Cabinet::variants(YourVariants::class)`";
                    }
                }
                foreach ($folder->rules->sources as $source) {
                    if (! isset($this->sources[$source])) {
                        $problems[] = "the fixed folder `{$mount->base}/{$folder->segment}` accepts the source `{$source}`, which isn't registered";
                    }
                }
                if ($folder->validate !== null && ! is_subclass_of($folder->validate, FolderRule::class)) {
                    $problems[] = "the fixed folder `{$mount->base}/{$folder->segment}` validates with `{$folder->validate}`, which does not implement ".FolderRule::class;
                }
            }
        }
        foreach ($this->mounts as $index => $mount) {
            foreach (array_slice($this->mounts, $index + 1) as $other) {
                if ($mount->base->equals($other->base) && $mount->model !== null && $other->model !== null) {
                    $problems[] = "two model types share the folder `{$mount->base}`";
                }
            }
        }
        foreach ($this->models as $model) {
            $identified = is_subclass_of($model, HasReferences::class) || is_subclass_of($model, Placeable::class);
            if ($identified && is_subclass_of($model, \Illuminate\Database\Eloquent\Model::class) && Relation::getMorphAlias($model) === $model) {
                $problems[] = "the model `{$model}` has references or records, but no morph alias; add it to `Relation::enforceMorphMap([...])`";
            }
        }

        return $problems;
    }

    private function basePath(string $base): FolderPath
    {
        try {
            return FolderPath::parse($base);
        } catch (Exceptions\InvalidPath) {
            $this->invalidBases[] = "`{$base}` isn't a valid folder path";

            return FolderPath::root()->child($base);
        }
    }

    /**
     * The fixed folders that the cases of `enum` declare.
     *
     * @return list<FixedFolder>
     */
    public static function fixedFolders(string $enum): array
    {
        if (! is_subclass_of($enum, BackedEnum::class)) {
            throw new InvalidArgumentException("`{$enum}` is not a backed enum");
        }

        return array_map(function (BackedEnum $case) {
            $segment = (string) $case->value;
            $attribute = Enums::attribute($case, Attributes\Folder::class);

            return new FixedFolder(
                segment: $segment,
                label: $attribute->label ?? Enums::titleCase($segment),
                rules: $attribute?->rules() ?? new Rules,
                disk: $attribute?->disk,
                validate: $attribute?->validate,
            );
        }, $enum::cases());
    }
}
