<?php

namespace Cabinet\Tests\Feature;

use Cabinet\Cabinet;
use Cabinet\Exceptions\CabinetException;
use Cabinet\ExternalInfo;
use Cabinet\Fit;
use Cabinet\FolderPath;
use Cabinet\Format;
use Cabinet\Kind;
use Cabinet\Rules;
use Cabinet\Sources\Link;
use Cabinet\Sources\Scheme;
use Cabinet\Sources\Vimeo;
use Cabinet\Sources\YouTube;
use Cabinet\Spec;
use Cabinet\Support\Files;
use Cabinet\Tests\TestCase;
use Cabinet\Transformers\Cloudflare;
use Cabinet\Transformers\Imgproxy;
use Cabinet\Transformers\Original;
use Illuminate\Support\Facades\Schema;
use PHPUnit\Framework\Attributes\Test;

/**
 * The tables of inputs and expected outputs in `spec/conformance`, which both packages must pass
 * (section 17 of the specification).
 */
final class ConformanceTest extends TestCase
{
    private static function table(string $name): array
    {
        $path = __DIR__."/../../../spec/conformance/{$name}.json";
        if (! is_file($path)) {
            self::markTestSkipped("spec/conformance/{$name}.json does not exist");
        }

        return json_decode((string) file_get_contents($path), true, flags: JSON_THROW_ON_ERROR);
    }

    #[Test]
    public function kinds(): void
    {
        $table = self::table('kinds');
        foreach ($table['mime_kinds'] as $case) {
            $this->assertSame($case['kind'], Kind::ofMime($case['mime'])->value, $case['mime']);
        }
        foreach ($table['extension_kinds'] as $case) {
            $this->assertSame($case['kind'], Kind::ofExtension($case['extension'])->value, $case['extension']);
        }
        foreach ($table['detect'] as $case) {
            $this->assertSame($case['kind'], Kind::ofFile($case['mime'], $case['name'])->value, $case['name']);
        }
        foreach ($table['sniff'] as $case) {
            $this->assertSame($case['mime'], Files::sniff((string) hex2bin($case['bytes'])), $case['bytes']);
        }
        foreach ($table['name_mimes'] as $case) {
            $this->assertSame($case['mime'], Files::mimeOfName($case['name']), $case['name']);
        }
        foreach ($table['mime_of'] as $case) {
            $this->assertSame($case['mime'], Files::mimeOf((string) hex2bin($case['bytes']), $case['name']), $case['name']);
        }
        foreach ($table['mime_extensions'] as $case) {
            $this->assertSame($case['extension'], Files::extensionOfMime($case['mime']), $case['mime']);
        }
        foreach ($table['storage'] as $case) {
            $this->assertSame($case['original'], 'original.'.Files::storedExtension($case['name'], $case['mime']), $case['name']);
        }
    }

    #[Test]
    public function paths(): void
    {
        $table = self::table('paths');
        foreach ($table['paths'] as $case) {
            try {
                $path = FolderPath::parse($case['path']);
                $this->assertTrue($case['valid'], $case['path']);
                $this->assertSame($case['normalized'], $path->value());
                $this->assertSame($case['reserved'], $path->isReserved());
            } catch (CabinetException $error) {
                $this->assertFalse($case['valid'], $case['path']);
                $this->assertSame($case['error'], $error->getMessage());
            }
        }
        foreach ($table['folder_names'] as $case) {
            try {
                $this->assertSame($case['stored'] ?? null, FolderPath::checkFolderName($case['name']), $case['name']);
                $this->assertTrue($case['valid']);
            } catch (CabinetException $error) {
                $this->assertFalse($case['valid'], $case['name']);
                $this->assertSame($case['error'], $error->getMessage());
            }
        }
        foreach ($table['children'] as $case) {
            $this->assertSame($case['path'], FolderPath::parse($case['base'])->child($case['key'])->value(), $case['key']);
        }
        foreach ($table['clean_file_names'] as $case) {
            $this->assertSame($case['clean'], Files::cleanName($case['name']), $case['name']);
        }
    }

    #[Test]
    public function rules(): void
    {
        $table = self::table('rules');
        foreach ($table['checks'] as $case) {
            $rules = Rules::fromArray($case['rules']);
            $this->assertSame($case['error'], $rules->refusal(Kind::from($case['kind']), $case['source'], $case['size']));
        }
        foreach ($table['narrowing'] as $case) {
            $this->assertSame($case['result'], Rules::fromArray($case['outer'])->narrow(Rules::fromArray($case['inner']))->toArray());
        }
        foreach ($table['megabytes'] as $case) {
            $this->assertSame($case['megabytes'], Rules::megabytes($case['bytes']), (string) $case['bytes']);
        }
    }

    #[Test]
    public function sources(): void
    {
        $table = self::table('sources');
        $link = Link::make();
        foreach ($table['link_schemes'] as $scheme) {
            $link->scheme(Scheme::make($scheme['name'])->kind(Kind::from($scheme['kind']))->embed(function (string $uri) {
                $parts = preg_split('/[:\/]/', $uri) ?: [];

                return 'https://open.spotify.com/embed/track/'.end($parts);
            }));
        }
        $cabinet = (new Cabinet)->source(new YouTube)->source(new Vimeo)->source($link);
        foreach ($table['cases'] as $case) {
            try {
                [$source, $id] = $cabinet->sourceForUrl($case['url']);
                $this->assertSame([$case['source'], $case['id'], $case['kind']], [$source->name(), $id, $source->kind($id)->value], $case['url']);
            } catch (CabinetException $error) {
                $this->assertNull($case['source'], $case['url']);
                $this->assertSame($case['error'], $error->getMessage());
            }
        }
        foreach ($table['ids'] as $case) {
            $this->assertSame($case['valid'], $cabinet->sourceNamed($case['source'])->isValidId($case['id']), $case['id']);
        }
        foreach ($table['previews'] as $case) {
            $this->assertEquals($case['preview'], $cabinet->sourceNamed($case['source'])->preview($case['id'], new ExternalInfo)->toArray(), $case['id']);
        }
        foreach ($table['link_titles'] as $case) {
            $info = $link->resolve($case['uri']);
            $this->assertSame([$case['title'], $case['url']], [$info->title, $info->url], $case['uri']);
        }
    }

    #[Test]
    public function variants(): void
    {
        $table = self::table('variants');
        foreach ($table['sizes'] as $case) {
            $spec = self::spec($case['spec']);
            [$resize, $output] = $spec->targetSize(...$case['original']);
            $crop = $spec->fit === Fit::Cover && $resize !== $output
                ? ['x' => intdiv($resize[0] - $output[0], 2), 'y' => intdiv($resize[1] - $output[1], 2), 'width' => $output[0], 'height' => $output[1]]
                : null;
            $this->assertSame([$case['resize'], $case['crop'], $case['output']], [$resize, $crop, $output], $case['spec'].' of '.implode('x', $case['original']));
        }
        foreach ($table['formats'] as $case) {
            $output = Spec::original()->withFormat(self::format($case['format']))->outputFormat(self::format($case['original']));
            $native = $output === Format::Avif ? Format::Webp : $output;
            $this->assertSame([$case['output'], $case['native'], $case['extension'], $case['mime']], [$output->value, $native->value, $native->extension(), $native->mime()]);
        }
        $imgproxy = new Imgproxy($table['imgproxy_base']);
        $signed = (new Imgproxy($table['imgproxy_base']))->signed($table['imgproxy_key'], $table['imgproxy_salt']);
        $cloudflare = new Cloudflare('https://example.com');
        foreach ($table['urls'] as $case) {
            $spec = self::spec($case['spec'])->withFormat(self::format($case['format']))->withQuality($case['quality']);
            $original = new Original($case['original']);
            $this->assertSame($case['imgproxy'], $imgproxy->url($original, $spec));
            $this->assertSame($case['imgproxy_signed'], $signed->url($original, $spec));
            $this->assertSame($case['cloudflare'], $cloudflare->url($original, $spec));
        }
    }

    #[Test]
    public function schema(): void
    {
        $table = self::table('schema');
        $this->assertSame(2, $table['schema_version']);
        $this->assertFileExists(__DIR__."/../../database/migrations/{$table['migration']}.php");
        foreach ($table['drivers']['sqlite'] as $name => $expected) {
            $columns = array_map(fn (array $column) => [
                'name' => $column['name'],
                'type' => strtolower($column['type_name']),
                'nullable' => $column['nullable'],
                'default' => $column['default'] === null ? null : trim((string) $column['default'], "'"),
            ], Schema::getColumns($name));
            $this->assertSame(array_map(fn (array $column) => [
                'name' => $column['name'],
                'type' => strtolower($column['type']),
                'nullable' => $column['nullable'],
                'default' => $column['default'],
            ], $expected['columns']), $columns, $name);

            $indexes = collect(Schema::getIndexes($name))
                ->map(fn (array $index) => ['name' => $index['primary'] ? 'primary' : $index['name'], 'columns' => $index['columns'], 'unique' => $index['unique'], 'primary' => $index['primary']])
                ->sortBy('name')->values()->all();
            $this->assertSame(collect($expected['indexes'])->sortBy('name')->values()->all(), $indexes, $name);

            $foreign = array_map(fn (array $key) => [$key['columns'], $key['foreign_table'], $key['foreign_columns'], $key['on_delete']], Schema::getForeignKeys($name));
            $this->assertSame(array_map(fn (array $key) => [$key['columns'], $key['table'], $key['foreign_columns'], $key['on_delete']], $expected['foreign_keys']), $foreign, $name);
        }
    }

    private static function spec(string $text): Spec
    {
        if ($text === 'original') {
            return Spec::original();
        }
        preg_match('/^(\w+)\(([\d, ]+)\)$/', $text, $match);
        $sizes = array_map('intval', explode(',', $match[2]));

        return match ($match[1]) {
            'cover' => Spec::cover(...$sizes),
            'contain' => Spec::contain(...$sizes),
            'fill' => Spec::fill(...$sizes),
            'width' => Spec::width($sizes[0]),
            'height' => Spec::height($sizes[0]),
        };
    }

    private static function format(?string $format): ?Format
    {
        return $format === null ? null : Format::from($format);
    }
}
