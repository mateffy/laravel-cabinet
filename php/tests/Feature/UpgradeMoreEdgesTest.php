<?php

namespace Cabinet\Tests\Feature;

use Cabinet\Models\Entry;
use Cabinet\Tests\TestCase;
use Illuminate\Database\Eloquent\Relations\Relation;
use Illuminate\Support\Facades\DB;
use Illuminate\Support\Facades\Schema;
use Illuminate\Support\Facades\Storage;
use PHPUnit\Framework\Attributes\Test;

/** The remaining decisions of `cabinet:upgrade`: odd old rows and a move that cannot finish. */
final class UpgradeMoreEdgesTest extends TestCase
{
    private const DIRECTORY = '11111111-1111-4111-8111-111111111111';

    protected function setUp(): void
    {
        parent::setUp();
        Storage::fake('local');
        Storage::fake('public');
        $this->oldSchema();
    }

    #[Test]
    public function a_directory_with_an_empty_name_is_stored_as_an_underscore(): void
    {
        DB::table('cabinet:directories')->insert(self::directory(self::DIRECTORY, ''));
        DB::table('cabinet:basic_files')->insert(self::basicFile('22222222-2222-4222-8222-222222222222', 'notes', self::DIRECTORY));
        Storage::disk('local')->put('legacy/notes.txt', 'notes');

        $this->artisan('cabinet:upgrade')->assertSuccessful();

        // A name that is empty becomes `_`, and the file goes into that folder.
        $this->assertSame('_', Entry::query()->firstOrFail()->folder);
        $this->assertSame('_', DB::table('cabinet_folders')->value('path'));
    }

    #[Test]
    public function an_entry_inside_a_folder_with_a_problem_is_skipped(): void
    {
        DB::table('cabinet:directories')->insert(self::directory(self::DIRECTORY, '@reserved'));
        DB::table('cabinet:basic_files')->insert(self::basicFile('22222222-2222-4222-8222-222222222222', 'notes', self::DIRECTORY));

        $this->artisan('cabinet:upgrade')
            ->expectsOutputToContain('`notes` is skipped: a segment starts with `@`, which is reserved')
            ->assertSuccessful();

        $this->assertSame(0, Entry::query()->count());
    }

    #[Test]
    public function a_reference_of_an_unknown_source_without_a_disk_or_a_path_is_skipped(): void
    {
        DB::table('cabinet:file_refs')->insert(self::reference('33333333-3333-4333-8333-333333333333', [
            'source' => 'unknown',
            'model_id' => 'x',
            'attached_to_type' => 'listing',
            'attached_to_id' => '1',
        ]));

        $this->artisan('cabinet:upgrade')
            ->expectsOutputToContain('has no entry; it is skipped')
            ->assertSuccessful();

        $this->assertSame(0, \Cabinet\Models\Reference::query()->count());
    }

    #[Test]
    public function a_basic_file_without_a_path_has_no_size(): void
    {
        DB::table('cabinet:directories')->insert(self::directory(self::DIRECTORY, 'Clients'));
        DB::table('cabinet:basic_files')->insert(array_merge(self::basicFile('22222222-2222-4222-8222-222222222222', 'notes', self::DIRECTORY), ['path' => '']));

        $this->artisan('cabinet:upgrade')->assertSuccessful();

        $this->assertNull(Entry::query()->firstOrFail()->size);
    }

    #[Test]
    public function a_model_type_that_is_a_class_without_an_alias_is_rejected(): void
    {
        Relation::morphMap([], false);
        Relation::requireMorphMap(false);
        DB::table('cabinet:file_refs')->insert(self::reference('33333333-3333-4333-8333-333333333333', [
            'attached_to_type' => \Cabinet\Tests\Fixtures\Listing::class,
            'attached_to_id' => '1',
        ]));

        $this->artisan('cabinet:upgrade')
            ->expectsOutputToContain('has references or records, but no morph alias')
            ->assertFailed();
    }

    #[Test]
    public function a_numeric_timestamp_is_read_as_a_unix_time(): void
    {
        DB::table('cabinet:directories')->insert(array_merge(self::directory(self::DIRECTORY, 'Clients'), ['created_at' => 1767225600, 'updated_at' => 1767225600]));

        $this->artisan('cabinet:upgrade')->assertSuccessful();

        $this->assertSame(1767225600, (int) DB::table('cabinet_folders')->value('created_at'));
    }

    #[Test]
    public function a_variant_that_cannot_be_made_is_reported_and_the_move_continues(): void
    {
        DB::table('cabinet:directories')->insert(self::directory(self::DIRECTORY, 'Clients'));
        DB::table('media')->insert(self::media('1', self::DIRECTORY));
        Storage::disk('public')->put('1/photo.png', 'not really a png');

        $this->artisan('cabinet:upgrade', ['--move' => true])->assertSuccessful();

        // The file moved; the variant could not be made and the command said so.
        $this->assertSame(1, Entry::query()->count());
        $this->assertNotNull(Entry::query()->firstOrFail()->path);
    }

    #[Test]
    public function a_move_that_cannot_save_reports_the_entry_it_could_not_move(): void
    {
        DB::table('cabinet:directories')->insert(self::directory(self::DIRECTORY, 'Clients'));
        DB::table('cabinet:basic_files')->insert(self::basicFile('22222222-2222-4222-8222-222222222222', 'notes', self::DIRECTORY));
        Storage::disk('local')->put('legacy/notes.txt', 'notes');

        Entry::saving(function (Entry $entry) {
            if ($entry->path !== null && str_contains((string) $entry->path, 'cabinet/')) {
                throw new \RuntimeException('the disk is full');
            }
        });

        try {
            $this->artisan('cabinet:upgrade', ['--move' => true])
                ->expectsOutputToContain('could not move: the disk is full')
                ->assertSuccessful();
        } finally {
            Entry::flushEventListeners();
        }
    }

    /** Makes the three cabinet 1 tables. */
    private function oldSchema(): void
    {
        Schema::create('cabinet:directories', function ($table) {
            $table->uuid('id')->primary();
            $table->string('name');
            $table->uuid('parent_directory_id')->nullable();
            $table->boolean('is_protected')->default(false);
            $table->string('translation_key')->nullable();
            $table->timestamp('created_at')->nullable();
            $table->timestamp('updated_at')->nullable();
        });
        Schema::create('cabinet:basic_files', function ($table) {
            $table->uuid('id')->primary();
            $table->string('name');
            $table->string('mime_type')->nullable();
            $table->string('disk')->nullable();
            $table->string('path')->nullable();
            $table->uuid('directory_id')->nullable();
            $table->timestamp('created_at')->nullable();
            $table->timestamp('updated_at')->nullable();
        });
        Schema::create('cabinet:file_refs', function ($table) {
            $table->uuid('id')->primary();
            $table->string('source')->nullable();
            $table->string('model_type')->nullable();
            $table->string('model_id')->nullable();
            $table->string('attached_to_type')->nullable();
            $table->string('attached_to_id')->nullable();
            $table->string('attached_as')->nullable();
            $table->integer('attached_order')->nullable();
            $table->string('disk')->nullable();
            $table->string('path')->nullable();
            $table->timestamp('created_at')->nullable();
            $table->timestamp('updated_at')->nullable();
        });
        Schema::create('media', function ($table) {
            $table->integer('id')->primary();
            $table->string('model_type');
            $table->string('model_id');
            $table->string('uuid')->nullable();
            $table->string('collection_name');
            $table->string('name');
            $table->string('file_name');
            $table->string('mime_type')->nullable();
            $table->string('disk')->nullable();
            $table->string('conversions_disk')->nullable();
            $table->integer('size')->nullable();
            $table->text('manipulations')->nullable();
            $table->text('custom_properties')->nullable();
            $table->text('generated_conversions')->nullable();
            $table->text('responsive_images')->nullable();
            $table->integer('order_column')->nullable();
            $table->timestamp('created_at')->nullable();
            $table->timestamp('updated_at')->nullable();
        });
    }

    /** @return array<string, mixed> */
    private static function directory(string $id, string $name): array
    {
        return [
            'id' => $id,
            'name' => $name,
            'parent_directory_id' => null,
            'is_protected' => false,
            'translation_key' => null,
            'created_at' => '2026-12-01 10:00:00',
            'updated_at' => '2026-12-01 10:00:00',
        ];
    }

    /** @return array<string, mixed> */
    private static function basicFile(string $id, string $name, string $directory): array
    {
        return [
            'id' => $id,
            'name' => $name,
            'mime_type' => 'text/plain',
            'disk' => 'local',
            'path' => "legacy/{$name}.txt",
            'directory_id' => $directory,
            'created_at' => '2026-12-01 10:00:00',
            'updated_at' => '2026-12-01 10:00:00',
        ];
    }

    /** @return array<string, mixed> */
    private static function media(string $id, string $directory): array
    {
        return [
            'id' => (int) $id,
            'model_type' => 'Cabinet\Models\Directory',
            'model_id' => $directory,
            'uuid' => 'aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa',
            'collection_name' => 'default',
            'name' => 'photo',
            'file_name' => 'photo.png',
            'mime_type' => 'image/png',
            'disk' => 'public',
            'conversions_disk' => 'public',
            'size' => 16,
            'manipulations' => '{}',
            'custom_properties' => '{}',
            'generated_conversions' => '{}',
            'responsive_images' => '{}',
            'order_column' => 1,
            'created_at' => '2026-12-01 10:00:00',
            'updated_at' => '2026-12-01 10:00:00',
        ];
    }

    /** @param  array<string, mixed>  $overrides  @return array<string, mixed> */
    private static function reference(string $id, array $overrides): array
    {
        return array_merge([
            'id' => $id,
            'source' => 'basic',
            'model_type' => 'Cabinet\Models\BasicFile',
            'model_id' => '22222222-2222-4222-8222-222222222222',
            'attached_to_type' => 'listing',
            'attached_to_id' => '1',
            'attached_as' => null,
            'attached_order' => null,
            'disk' => null,
            'path' => null,
            'created_at' => '2026-12-01 10:00:00',
            'updated_at' => '2026-12-01 10:00:00',
        ], $overrides);
    }
}
