<?php

namespace Cabinet\Tests\Feature;

use Cabinet\Models\Entry;
use Cabinet\Models\Reference;
use Cabinet\Tests\TestCase;
use Illuminate\Support\Facades\DB;
use Illuminate\Support\Facades\Schema;
use Illuminate\Support\Facades\Storage;
use PHPUnit\Framework\Attributes\Test;

/**
 * The decisions of `cabinet:upgrade` that the ordinary cases do not reach: an empty old database,
 * the underscore table names, broken old rows, and the two ways a file cannot move.
 */
final class UpgradeEdgesTest extends TestCase
{
    protected function setUp(): void
    {
        parent::setUp();
        Storage::fake('public');
        Storage::fake('local');
    }

    #[Test]
    public function with_no_cabinet_one_tables_the_command_says_so(): void
    {
        $this->artisan('cabinet:upgrade')
            ->expectsOutputToContain('There is no cabinet 1 data to move.')
            ->assertSuccessful();
    }

    #[Test]
    public function the_underscore_table_names_are_read_too(): void
    {
        Schema::create('cabinet_directories', function ($table) {
            $table->uuid('id')->primary();
            $table->string('name');
            $table->uuid('parent_directory_id')->nullable();
            $table->boolean('is_protected')->default(false);
            $table->string('translation_key')->nullable();
            $table->timestamp('created_at')->nullable();
            $table->timestamp('updated_at')->nullable();
        });
        DB::table('cabinet_directories')->insert(self::directory('11111111-1111-4111-8111-111111111111', 'Clients'));

        $this->artisan('cabinet:upgrade')
            ->expectsOutputToContain('1 folders, 0 entries and 0 references were moved.')
            ->assertSuccessful();

        $this->assertSame('Clients', DB::table('cabinet_folders')->value('path'));
    }

    #[Test]
    public function a_directory_that_is_its_own_parent_goes_to_the_root(): void
    {
        $this->oldSchema();
        $id = '11111111-1111-4111-8111-111111111111';
        DB::table('cabinet:directories')->insert(self::directory($id, 'Loop', $id));

        $this->artisan('cabinet:upgrade')
            ->expectsOutputToContain("the directory `{$id}` is its own parent; it goes to the root")
            ->assertSuccessful();

        // The path is resolved at the root, but the directory itself is dropped: `Loop/Loop` is not
        // the path of anything.
        $this->assertSame(['Loop'], DB::table('cabinet_folders')->pluck('path')->all());
    }

    #[Test]
    public function broken_directories_are_skipped_with_a_reason(): void
    {
        $this->oldSchema();
        DB::table('cabinet:directories')->insert([
            self::directory('11111111-1111-4111-8111-111111111111', '@reserved'),
            self::directory('22222222-2222-4222-8222-222222222222', str_repeat('x', 600)),
            self::directory('33333333-3333-4333-8333-333333333333', 'Same'),
            self::directory('44444444-4444-4444-8444-444444444444', 'Same'),
        ]);
        // A path of more than 512 bytes: a very deep tree.
        $parent = null;
        for ($depth = 0; $depth < 9; $depth++) {
            $id = sprintf('50000000-0000-4000-8000-%012d', $depth);
            DB::table('cabinet:directories')->insert(self::directory($id, str_repeat('deep', 15), $parent));
            $parent = $id;
        }

        $this->artisan('cabinet:upgrade')
            ->expectsOutputToContain('the directory `@reserved` is skipped: a segment starts with `@`, which is reserved')
            ->expectsOutputToContain('the path is longer than 512 bytes')
            ->expectsOutputToContain('has the same path as another directory; its entries go to that folder')
            ->assertSuccessful();
    }

    #[Test]
    public function an_entry_with_a_directory_that_is_gone_is_skipped(): void
    {
        $this->oldSchema();
        DB::table('cabinet:basic_files')->insert(self::basicFile('44444444-4444-4444-8444-444444444444', 'gone', '99999999-9999-4999-8999-999999999999'));

        $this->artisan('cabinet:upgrade')
            ->expectsOutputToContain('`gone` points to a directory that does not exist; it is skipped')
            ->assertSuccessful();

        $this->assertSame(0, Entry::query()->count());
    }

    #[Test]
    public function a_reference_that_has_no_entry_is_skipped(): void
    {
        $this->oldSchema();
        DB::table('cabinet:file_refs')->insert(self::reference('11111111-1111-4111-8111-111111111111', [
            'attached_to_type' => 'listing',
            'attached_to_id' => '1',
            'path' => 'legacy/missing.txt',
        ]));

        $this->artisan('cabinet:upgrade')
            ->expectsOutputToContain('the reference to `legacy/missing.txt` has no entry; it is skipped')
            ->assertSuccessful();

        $this->assertSame(0, Reference::query()->count());
    }

    #[Test]
    public function a_reference_without_a_model_or_with_an_overlong_key_is_skipped(): void
    {
        $this->oldSchema();
        DB::table('cabinet:directories')->insert(self::directory('22222222-2222-4222-8222-222222222222', 'Clients'));
        DB::table('cabinet:basic_files')->insert(self::basicFile('44444444-4444-4444-8444-444444444444', 'notes', '22222222-2222-4222-8222-222222222222'));
        DB::table('cabinet:file_refs')->insert([
            self::reference('11111111-1111-4111-8111-111111111111', ['attached_to_type' => '', 'attached_to_id' => '']),
            self::reference('33333333-3333-4333-8333-333333333333', ['attached_to_id' => str_repeat('k', 200)]),
        ]);

        $this->artisan('cabinet:upgrade')
            ->expectsOutputToContain('a reference without a model stays in the old table')
            ->expectsOutputToContain('has a model key longer than 191 bytes; it is skipped')
            ->assertSuccessful();

        $this->assertSame(0, Reference::query()->count());
    }

    #[Test]
    public function a_reference_with_an_overlong_role_is_skipped(): void
    {
        $this->oldSchema();
        DB::table('cabinet:directories')->insert(self::directory('22222222-2222-4222-8222-222222222222', 'Clients'));
        DB::table('cabinet:basic_files')->insert(self::basicFile('44444444-4444-4444-8444-444444444444', 'notes', '22222222-2222-4222-8222-222222222222'));
        DB::table('cabinet:file_refs')->insert(self::reference('11111111-1111-4111-8111-111111111111', [
            'attached_to_type' => 'listing',
            'attached_to_id' => '1',
            'attached_as' => str_repeat('r', 70),
        ]));

        $this->artisan('cabinet:upgrade')
            ->expectsOutputToContain('has a role longer than 64 bytes; it is skipped')
            ->assertSuccessful();

        $this->assertSame(0, Reference::query()->count());
    }

    #[Test]
    public function two_references_that_say_the_same_thing_become_one(): void
    {
        $this->oldSchema();
        DB::table('cabinet:directories')->insert(self::directory('22222222-2222-4222-8222-222222222222', 'Clients'));
        DB::table('cabinet:basic_files')->insert(self::basicFile('44444444-4444-4444-8444-444444444444', 'notes', '22222222-2222-4222-8222-222222222222'));
        $row = [
            'source' => 'basic',
            'model_type' => 'Cabinet\Models\BasicFile',
            'model_id' => '44444444-4444-4444-8444-444444444444',
            'attached_to_type' => 'listing',
            'attached_to_id' => '1',
            'attached_as' => 'cover',
        ];
        DB::table('cabinet:file_refs')->insert([
            self::reference('11111111-1111-4111-8111-111111111111', $row),
            self::reference('33333333-3333-4333-8333-333333333333', $row),
        ]);

        $this->artisan('cabinet:upgrade')->assertSuccessful();

        $this->assertSame(1, Reference::query()->count());
    }

    #[Test]
    public function a_reference_reaches_its_entry_through_the_disk_and_the_path(): void
    {
        $this->oldSchema();
        DB::table('cabinet:directories')->insert(self::directory('22222222-2222-4222-8222-222222222222', 'Clients'));
        DB::table('cabinet:basic_files')->insert(self::basicFile('44444444-4444-4444-8444-444444444444', 'notes', '22222222-2222-4222-8222-222222222222'));
        Storage::disk('local')->put('legacy/notes.txt', 'notes');
        // A source that cabinet 1 did not use for these rows: the disk and the path find the entry.
        DB::table('cabinet:file_refs')->insert(self::reference('11111111-1111-4111-8111-111111111111', [
            'source' => 'other',
            'model_id' => '',
            'attached_to_type' => 'listing',
            'attached_to_id' => '1',
            'disk' => 'local',
            'path' => 'legacy/notes.txt',
        ]));

        $this->artisan('cabinet:upgrade')->assertSuccessful();

        $reference = Reference::query()->firstOrFail();
        $this->assertSame('listing', $reference->model_type);
        $this->assertSame(Entry::query()->firstOrFail()->id, $reference->entry_id);
    }

    #[Test]
    public function a_move_reports_a_file_that_is_not_on_its_disk(): void
    {
        $this->oldSchema();
        DB::table('cabinet:directories')->insert(self::directory('22222222-2222-4222-8222-222222222222', 'Clients'));
        DB::table('cabinet:basic_files')->insert(self::basicFile('44444444-4444-4444-8444-444444444444', 'notes', '22222222-2222-4222-8222-222222222222'));

        // The row says `local`, the file was never written.
        $this->artisan('cabinet:upgrade', ['--move' => true])
            ->expectsOutputToContain('is not on the disk `local` at `legacy/notes.txt`; it stays where it is')
            ->assertSuccessful();

        $entry = Entry::query()->firstOrFail();
        $this->assertSame('legacy/notes.txt', $entry->path);
        $this->assertSame('local', $entry->disk);
    }

    #[Test]
    public function a_move_fills_a_size_that_the_old_row_did_not_have(): void
    {
        $this->oldSchema();
        DB::table('cabinet:directories')->insert(self::directory('22222222-2222-4222-8222-222222222222', 'Clients'));
        DB::table('cabinet:basic_files')->insert(self::basicFile('44444444-4444-4444-8444-444444444444', 'notes', '22222222-2222-4222-8222-222222222222'));
        Storage::disk('local')->put('legacy/notes.txt', 'notes');

        $this->artisan('cabinet:upgrade', ['--move' => true])->assertSuccessful();

        $entry = Entry::query()->firstOrFail();
        $this->assertSame(5, $entry->size);
        Storage::disk('local')->assertExists($entry->path);
    }

    /** Makes the three cabinet 1 tables, as cabinet 1 named them. */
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
    }

    /** @return array<string, mixed> */
    private static function directory(string $id, string $name, ?string $parent = null): array
    {
        return [
            'id' => $id,
            'name' => $name,
            'parent_directory_id' => $parent,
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

    /** @param  array<string, mixed>  $overrides  @return array<string, mixed> */
    private static function reference(string $id, array $overrides): array
    {
        return array_merge([
            'id' => $id,
            'source' => 'basic',
            'model_type' => 'Cabinet\Models\BasicFile',
            'model_id' => '44444444-4444-4444-8444-444444444444',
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
