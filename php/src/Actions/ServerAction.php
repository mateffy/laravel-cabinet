<?php

namespace Cabinet\Actions;

use Cabinet\Action;
use Cabinet\Exceptions\Rejected;
use Cabinet\FolderPath;
use Cabinet\Http\Access;
use Cabinet\Kind;
use Cabinet\Models\Entry;
use Closure;
use Illuminate\Contracts\Auth\Authenticatable;
use Illuminate\Database\Eloquent\Collection;
use LogicException;

/**
 * An action in the context menu of the browser. The handler gets the entries, the input and
 * the user, and gives an {@see ActionResult}. The authorizer gets `Action::Run` with the name of
 * the action before the handler runs.
 *
 * ```php
 * Cabinet::action(ServerAction::make('send-to-client', 'Send to client')
 *     ->kinds([Kind::Pdf])
 *     ->input([ActionInput::text('email', 'Email')])
 *     ->handle(fn (Collection $entries, array $input, ?User $user) => ActionResult::make()->message('Sent.')));
 * ```
 */
final class ServerAction
{
    private string $label;

    private ?string $icon = null;

    /** @var list<Kind> */
    private array $kinds = [];

    /** @var list<string>|Closure(): list<string> */
    private array|Closure $sources = [];

    /** @var list<string> */
    private array $folders = [];

    private bool $many = false;

    private ?string $confirm = null;

    private bool $danger = false;

    /** @var list<ActionInput> */
    private array $input = [];

    private ?Closure $handler = null;

    public function __construct(public readonly string $name, ?string $label = null)
    {
        $this->label = $label ?? $name;
    }

    public static function make(string $name, ?string $label = null): self
    {
        return new self($name, $label);
    }

    public function label(string $label): self
    {
        $this->label = $label;

        return $this;
    }

    /** A name from the React icon set, or a URL. */
    public function icon(?string $icon): self
    {
        $this->icon = $icon;

        return $this;
    }

    /** @param  list<Kind>  $kinds  The kinds of entries that the action shows for. Empty means all. */
    public function kinds(array $kinds): self
    {
        $this->kinds = array_values($kinds);

        return $this;
    }

    /** @param  list<string>|Closure(): list<string>  $sources  The sources of entries that the action shows for. Empty means all. */
    public function sources(array|Closure $sources): self
    {
        $this->sources = $sources instanceof Closure ? $sources : array_values($sources);

        return $this;
    }

    /** @param  list<string>  $folders  Path prefixes of the folders that the action shows in. Empty means all. */
    public function folders(array $folders): self
    {
        $this->folders = array_values($folders);

        return $this;
    }

    /** The action works on a selection of more than one entry. */
    public function many(bool $many = true): self
    {
        $this->many = $many;

        return $this;
    }

    /** A question to ask before the action runs. */
    public function confirm(?string $question): self
    {
        $this->confirm = $question;

        return $this;
    }

    /** Shows the action in red. */
    public function danger(bool $danger = true): self
    {
        $this->danger = $danger;

        return $this;
    }

    /** @param  list<ActionInput>  $input  Fields to ask for first. */
    public function input(array $input): self
    {
        $this->input = array_values($input);

        return $this;
    }

    /** `fn (Collection $entries, array $input, ?Authenticatable $user): ActionResult`. */
    public function handle(Closure $handler): self
    {
        $this->handler = $handler;

        return $this;
    }

    public function isMany(): bool
    {
        return $this->many;
    }

    /** Whether the action shows in the folder `path`. */
    public function showsIn(FolderPath $path): bool
    {
        if ($this->folders === []) {
            return true;
        }
        foreach ($this->folders as $prefix) {
            if ($path->isWithin(FolderPath::parse($prefix))) {
                return true;
            }
        }

        return false;
    }

    /** Why the action does not work on `entry`: a folder, a kind or a source that it does not show for. */
    public function refusal(Entry $entry): ?string
    {
        $sources = $this->sources instanceof Closure ? ($this->sources)() : $this->sources;
        $applies = $this->showsIn($entry->folderPath())
            && ($this->kinds === [] || in_array($entry->kind, $this->kinds, true))
            && ($sources === [] || in_array($entry->source, $sources, true));

        return $applies ? null : "the action `{$this->name}` doesn't work on `{$entry->name}`";
    }

    /**
     * Runs the action for `user`: checks the selection, asks the authorizer for `Action::Run` on
     * each entry, and calls the handler.
     *
     * @param  Collection<int, Entry>  $entries
     */
    public function run(Collection $entries, array $input, ?Authenticatable $user): ActionResult
    {
        if ($entries->isEmpty()) {
            throw new Rejected('choose at least one entry');
        }
        if ($entries->count() > 1 && ! $this->many) {
            throw new Rejected("the action `{$this->name}` works on one entry at a time");
        }
        foreach ($entries as $entry) {
            $refusal = $this->refusal($entry);
            if ($refusal !== null) {
                throw new Rejected($refusal);
            }
            Access::check($user, Action::Run, $entry->folderPath(), $entry, $this->name);
        }
        if ($this->handler === null) {
            throw new LogicException("the action `{$this->name}` has no handler");
        }
        $result = ($this->handler)($entries, $input, $user);

        return $result instanceof ActionResult ? $result : ActionResult::make()->refresh();
    }

    /** The action as the HTTP API gives it: `ActionInfo`. */
    public function info(): array
    {
        return [
            'name' => $this->name,
            'label' => $this->label,
            'icon' => $this->icon,
            'kinds' => array_map(fn (Kind $kind) => $kind->value, $this->kinds),
            'sources' => array_values($this->sources instanceof Closure ? ($this->sources)() : $this->sources),
            'many' => $this->many,
            'confirm' => $this->confirm,
            'danger' => $this->danger,
            'input' => array_map(fn (ActionInput $input) => $input->toArray(), $this->input),
        ];
    }
}
