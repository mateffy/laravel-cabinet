<?php

namespace Cabinet\Tests\Feature;

use Cabinet\Models\Entry;
use Cabinet\Models\Reference;
use Cabinet\Tests\Fixtures\Listing;
use Cabinet\Tests\TestCase;
use Illuminate\Support\Facades\DB;
use Illuminate\Support\Facades\Schema;
use Illuminate\Support\Facades\Storage;
use PHPUnit\Framework\Attributes\Test;

/**
 * The upgrade from cabinet 1: the three v1 migrations in `Fixtures/cabinet1` make the old tables,
 * and the test fills them the way cabinet 1 did.
 */
final class UpgradeTest extends TestCase
{
    private const DIRECTORY = '11111111-1111-4111-8111-111111111111';
    private const IMAGES = '22222222-2222-4222-8222-222222222222';
    private const PROTECTED = '33333333-3333-4333-8333-333333333333';
    private const BASIC = '44444444-4444-4444-8444-444444444444';
    private const LOST = '55555555-5555-4555-8555-555555555555';

    protected function defineDatabaseMigrations(): void
    {
        parent::defineDatabaseMigrations();
        $this->loadMigrationsFrom(__DIR__.'/../Fixtures/cabinet1');
    }

    protected function setUp(): void
    {
        parent::setUp();
        Storage::fake('public');
    }

    #[Test]
    public function the_command_moves_the_data_and_can_run_twice(): void
    {
        $listing = $this->seedCabinetOne();

        $this->artisan('cabinet:upgrade')
            ->expectsOutputToContain('2 folders, 2 entries and 2 references were moved.')
            ->assertSuccessful();

        $folders = DB::table('cabinet_folders')->orderBy('path')->pluck('parent', 'path')->all();
        $this->assertSame(['Clients' => '', 'Clients/Images' => 'Clients'], $folders);
        $this->assertFalse(Schema::hasTable('cabinet_folders') && DB::table('cabinet_folders')->where('path', 'Library')->exists());

        $media = Entry::query()->where('external_id', 'media:1')->firstOrFail();
        $this->assertSame('Clients', $media->folder);
        $this->assertSame('photo', $media->name);
        $this->assertSame('image', $media->kind->value);
        $this->assertSame('disk', $media->source);
        $this->assertSame('public', $media->disk);
        $this->assertSame('1/photo.png', $media->path);
        $this->assertSame(3, $media->position);
        $this->assertSame([], $media->metadata);

        $basic = Entry::query()->where('external_id', 'basic:'.self::BASIC)->firstOrFail();
        $this->assertSame('Clients/Images', $basic->folder);
        $this->assertSame('notes', $basic->name);
        $this->assertSame('text', $basic->kind->value);
        $this->assertSame('local', $basic->disk);
        $this->assertSame('legacy/notes.txt', $basic->path);
        $this->assertSame(7, $basic->size);
        $this->assertSame('disk', $basic->source);

        $references = Reference::query()->orderBy('role')->get();
        $this->assertCount(2, $references);
        $this->assertSame(['cover', 'default'], $references->pluck('role')->all());
        $this->assertSame('listing', $references->first()->model_type);
        $this->assertSame((string) $listing->id, $references->first()->model_key);
        $this->assertSame($media->id, $references->first()->entry_id);
        $this->assertSame($basic->id, $references->last()->entry_id);
        $this->assertSame(0, $references->last()->position);

        // The bytes stay where they are.
        Storage::disk('public')->assertExists('1/photo.png');
        Storage::disk('local')->assertExists('legacy/notes.txt');
        Storage::disk('local')->assertMissing("cabinet/{$media->id}/original.png");

        $updatedAt = $media->updated_at?->getTimestamp();
        $this->artisan('cabinet:upgrade')
            ->expectsOutputToContain('0 folders, 0 entries and 0 references were moved.')
            ->assertSuccessful();
        $this->assertSame(2, DB::table('cabinet_folders')->count());
        $this->assertSame(2, Entry::query()->count());
        $this->assertSame(2, Reference::query()->count());
        $this->assertSame($updatedAt, $this->fresh($media)->updated_at?->getTimestamp());
    }

    #[Test]
    public function dry_run_writes_nothing(): void
    {
        $this->seedCabinetOne();

        $this->artisan('cabinet:upgrade', ['--dry-run' => true, '--move' => true, '--drop-old' => true])
            ->expectsOutputToContain('2 folders, 2 entries and 2 references would be moved.')
            ->expectsOutputToContain('The old tables would be dropped.')
            ->assertSuccessful();

        $this->assertSame(0, DB::table('cabinet_folders')->count());
        $this->assertSame(0, Entry::query()->count());
        $this->assertSame(0, Reference::query()->count());
        $this->assertTrue(Schema::hasTable('cabinet:directories'));
        Storage::disk('public')->assertExists('1/photo.png');
        Storage::disk('local')->assertExists('legacy/notes.txt');
        $this->assertDirectoryDoesNotExist(Storage::disk('local')->path('cabinet'));
    }

    #[Test]
    public function move_moves_the_bytes_and_makes_the_variants(): void
    {
        $this->seedCabinetOne();

        $this->artisan('cabinet:upgrade', ['--move' => true])
            ->expectsOutputToContain('2 files are in the version 2 layout.')
            ->assertSuccessful();

        $media = Entry::query()->where('external_id', 'media:1')->firstOrFail();
        $this->assertSame('local', $media->disk);
        $this->assertSame("cabinet/{$media->id}/original.png", $media->path);
        Storage::disk('local')->assertExists($media->path);
        Storage::disk('public')->assertMissing('1/photo.png');
        $this->assertSame(['card', 'thumb', 'wide'], array_keys($media->variants));
        Storage::disk('local')->assertExists("cabinet/{$media->id}/thumb.webp");
        Storage::disk('local')->assertExists("cabinet/{$media->id}/card.jpg");
        Storage::disk('local')->assertExists("cabinet/{$media->id}/wide.png");

        $basic = Entry::query()->where('external_id', 'basic:'.self::BASIC)->firstOrFail();
        $this->assertSame("cabinet/{$basic->id}/original.txt", $basic->path);
        Storage::disk('local')->assertExists($basic->path);
        Storage::disk('local')->assertMissing('legacy/notes.txt');

        $this->artisan('cabinet:upgrade', ['--move' => true])
            ->expectsOutputToContain('0 files are in the version 2 layout.')
            ->assertSuccessful();
    }

    #[Test]
    public function drop_old_drops_the_old_tables(): void
    {
        $this->seedCabinetOne();

        $this->artisan('cabinet:upgrade', ['--drop-old' => true])
            ->expectsOutputToContain('The old tables are dropped.')
            ->assertSuccessful();

        $this->assertFalse(Schema::hasTable('cabinet:directories'));
        $this->assertFalse(Schema::hasTable('cabinet:basic_files'));
        $this->assertFalse(Schema::hasTable('cabinet:file_refs'));
        // The Media Library table belongs to the application; the upgrade leaves it alone.
        $this->assertTrue(Schema::hasTable('media'));
        $this->assertSame(2, Entry::query()->count());
    }

    #[Test]
    public function drop_old_waits_for_the_candidates_of_a_fixed_folder(): void
    {
        $this->seedCabinetOne(withProtected: true);

        $this->artisan('cabinet:upgrade', ['--drop-old' => true])
            ->expectsOutputToContain('The old tables stay')
            ->assertSuccessful();

        $this->assertTrue(Schema::hasTable('cabinet:directories'));
        $this->assertSame(0, DB::table('cabinet_folders')->where('path', 'Library')->count());
    }

    #[Test]
    public function protected_directories_are_listed_as_candidates(): void
    {
        $this->seedCabinetOne(withProtected: true, basicInProtected: true);

        $this->artisan('cabinet:upgrade', ['--dry-run' => true])
            ->expectsOutputToContain('`Library` is protected and has the translation key `app.library`')
            ->expectsOutputToContain('is inside `Library`, which is a candidate for a fixed folder; it is skipped')
            ->assertSuccessful();

        $this->assertSame(0, Entry::query()->where('external_id', 'basic:'.self::LOST)->count());
    }

    #[Test]
    public function a_model_without_a_morph_alias_is_refused(): void
    {
        $this->seedCabinetOne();
        DB::table('cabinet:file_refs')->insert([
            'id' => '66666666-6666-4666-8666-666666666666',
            'source' => 'spatie-media',
            'model_type' => 'Spatie\MediaLibrary\MediaCollections\Models\Media',
            'model_id' => 1,
            'attached_to_type' => 'App\Models\Post',
            'attached_to_id' => '77777777-7777-4777-8777-777777777777',
            'attached_as' => 'cover',
            'created_at' => '2026-12-01 10:00:00',
            'updated_at' => '2026-12-01 10:00:00',
        ]);

        $this->artisan('cabinet:upgrade')
            ->expectsOutputToContain('the model `App\Models\Post` has references or records, but no morph alias')
            ->assertFailed();

        $this->assertSame(0, DB::table('cabinet_folders')->count());
        $this->assertSame(0, Entry::query()->count());
        $this->assertSame(0, Reference::query()->count());
    }

    /** Fills the v1 tables: two directories, a basic file, a media item and two references. */
    private function seedCabinetOne(bool $withProtected = false, bool $basicInProtected = false): Listing
    {
        $listing = Listing::query()->create(['title' => 'A listing']);
        $this->directory(self::DIRECTORY, 'Clients');
        $this->directory(self::IMAGES, 'Images', self::DIRECTORY);
        if ($withProtected) {
            $this->directory(self::PROTECTED, 'Library', null, protected: true, key: 'app.library');
        }
        DB::table('cabinet:basic_files')->insert([
            'id' => self::BASIC,
            'name' => 'notes',
            'mime_type' => 'text/plain',
            'disk' => 'local',
            'path' => 'legacy/notes.txt',
            'directory_id' => self::IMAGES,
            'created_at' => '2026-12-01 10:00:00',
            'updated_at' => '2026-12-02 10:00:00',
        ]);
        Storage::disk('local')->put('legacy/notes.txt', 'seven!!');
        if ($basicInProtected) {
            DB::table('cabinet:basic_files')->insert([
                'id' => self::LOST,
                'name' => 'lost',
                'mime_type' => 'text/plain',
                'disk' => 'local',
                'path' => 'legacy/lost.txt',
                'directory_id' => self::PROTECTED,
                'created_at' => '2026-12-01 10:00:00',
                'updated_at' => '2026-12-01 10:00:00',
            ]);
            Storage::disk('local')->put('legacy/lost.txt', 'lost');
        }
        DB::table('media')->insert([
            [
                'id' => 1,
                'model_type' => 'Cabinet\Models\Directory',
                'model_id' => self::DIRECTORY,
                'uuid' => '88888888-8888-4888-8888-888888888888',
                'collection_name' => 'default',
                'name' => 'photo',
                'file_name' => 'photo.png',
                'mime_type' => 'image/png',
                'disk' => 'public',
                'conversions_disk' => 'public',
                'size' => 123,
                'manipulations' => '{}',
                'custom_properties' => '{}',
                'generated_conversions' => '{}',
                'responsive_images' => '{}',
                'order_column' => 3,
                'created_at' => '2026-12-01 10:00:00',
                'updated_at' => '2026-12-01 10:00:00',
            ],
            // A conversion: a media row of the media model, not a file of cabinet.
            [
                'id' => 2,
                'model_type' => 'Spatie\MediaLibrary\MediaCollections\Models\Media',
                'model_id' => 1,
                'uuid' => '99999999-9999-4999-8999-999999999999',
                'collection_name' => 'thumbnail',
                'name' => 'photo',
                'file_name' => 'photo.png',
                'mime_type' => 'image/png',
                'disk' => 'public',
                'conversions_disk' => 'public',
                'size' => 40,
                'manipulations' => '{}',
                'custom_properties' => '{}',
                'generated_conversions' => '{}',
                'responsive_images' => '{}',
                'order_column' => 3,
                'created_at' => '2026-12-01 10:00:00',
                'updated_at' => '2026-12-01 10:00:00',
            ],
            // A media item of an application model, not of cabinet.
            [
                'id' => 3,
                'model_type' => 'App\Models\User',
                'model_id' => '1234',
                'uuid' => 'aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa',
                'collection_name' => 'avatar',
                'name' => 'avatar',
                'file_name' => 'avatar.png',
                'mime_type' => 'image/png',
                'disk' => 'public',
                'conversions_disk' => 'public',
                'size' => 12,
                'manipulations' => '{}',
                'custom_properties' => '{}',
                'generated_conversions' => '{}',
                'responsive_images' => '{}',
                'order_column' => 1,
                'created_at' => '2026-12-01 10:00:00',
                'updated_at' => '2026-12-01 10:00:00',
            ],
        ]);
        Storage::disk('public')->put('1/photo.png', self::png(120, 60));
        DB::table('cabinet:file_refs')->insert([
            [
                'id' => 'bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb',
                'source' => 'spatie-media',
                'model_type' => 'Spatie\MediaLibrary\MediaCollections\Models\Media',
                'model_id' => 1,
                'attached_to_type' => 'listing',
                'attached_to_id' => (string) $listing->id,
                'attached_as' => 'cover',
                'attached_order' => 0,
                'created_at' => '2026-12-01 10:00:00',
                'updated_at' => '2026-12-01 10:00:00',
            ],
            [
                'id' => 'cccccccc-cccc-4ccc-8ccc-cccccccccccc',
                'source' => 'basic',
                'model_type' => 'Cabinet\Models\BasicFile',
                'model_id' => self::BASIC,
                'attached_to_type' => 'listing',
                'attached_to_id' => (string) $listing->id,
                'attached_as' => null,
                'attached_order' => null,
                'created_at' => '2026-12-01 10:00:00',
                'updated_at' => '2026-12-01 10:00:00',
            ],
        ]);

        return $listing;
    }

    private function directory(string $id, string $name, ?string $parent = null, bool $protected = false, ?string $key = null): void
    {
        DB::table('cabinet:directories')->insert([
            'id' => $id,
            'name' => $name,
            'parent_directory_id' => $parent,
            'is_protected' => $protected,
            'translation_key' => $key,
            'created_at' => '2026-12-01 10:00:00',
            'updated_at' => '2026-12-01 10:00:00',
        ]);
    }
}
