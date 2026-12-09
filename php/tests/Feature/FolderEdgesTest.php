<?php

namespace Cabinet\Tests\Feature;

use Cabinet\Exceptions\Conflict;
use Cabinet\Exceptions\FolderNotFound;
use Cabinet\Exceptions\Rejected;
use Cabinet\Folder;
use Cabinet\Kind;
use Cabinet\Models\Entry;
use Cabinet\Sources\BaseSource;
use Cabinet\Tests\Fixtures\ContactFolder;
use Cabinet\Tests\Fixtures\Listing;
use Cabinet\Tests\Fixtures\Unmapped;
use Cabinet\Tests\TestCase;
use Illuminate\Http\UploadedFile;
use Illuminate\Support\Facades\Storage;
use PHPUnit\Framework\Attributes\Test;

/** The folder and entry paths that the ordinary tests do not reach. */
final class FolderEdgesTest extends TestCase
{
    #[Test]
    public function a_folder_is_its_path_as_a_string_and_as_json(): void
    {
        $folder = Folder::at('crm/contacts/1/documents');

        $this->assertSame('crm/contacts/1/documents', (string) $folder);
        $this->assertSame('crm/contacts/1/documents', json_decode((string) json_encode($folder), true));
    }

    #[Test]
    public function renaming_a_folder_that_is_not_stored_is_a_folder_not_found(): void
    {
        $this->expectException(FolderNotFound::class);
        Folder::at('nowhere')->rename('elsewhere');
    }

    #[Test]
    public function renaming_a_folder_to_the_name_it_has_does_nothing(): void
    {
        $folder = Folder::at('archive')->create('2026');

        $this->assertSame('archive/2026', (string) $folder->rename('2026'));
    }

    #[Test]
    public function renaming_a_folder_to_a_name_that_is_taken_is_a_conflict(): void
    {
        Folder::at('archive')->create('2026');
        Folder::at('archive')->create('2025');

        $this->expectException(Conflict::class);
        $this->expectExceptionMessage('already exists');
        Folder::at('archive/2025')->rename('2026');
    }

    #[Test]
    public function clear_removes_the_entries_but_keeps_the_folders(): void
    {
        $folder = Folder::at('archive')->create('2026');
        $folder->addBytes('a.txt', 'a');
        Folder::at('archive/2026')->create('October')->addBytes('nested.txt', 'nested');

        $folder->clear();

        $this->assertSame(0, $folder->entries()->count());
        $this->assertSame(1, Folder::at('archive/2026/October')->entries()->count());
        $this->assertTrue(Folder::at('archive/2026/October')->exists());
    }

    #[Test]
    public function clear_recursive_of_a_folder_removes_what_is_inside_it(): void
    {
        $folder = Folder::at('archive')->create('2026');
        Folder::at('archive/2026')->create('October')->addBytes('nested.txt', 'nested');
        Folder::at('inbox')->addBytes('b.txt', 'b');

        $folder->clearRecursive();

        // The entry inside `archive` is gone with the folder that held it; the one in `inbox` stays.
        $this->assertSame(1, Entry::query()->count());
        $this->assertFalse(Folder::at('archive/2026/October')->exists());
        $this->assertTrue(Folder::at('archive/2026')->exists());
        $this->assertSame(1, Folder::at('inbox')->entries()->count());
    }

    #[Test]
    public function an_upload_keeps_the_name_it_is_given(): void
    {
        $entry = Folder::at('inbox')->addUpload(UploadedFile::fake()->createWithContent('photo.png', self::png(8, 8)), 'Cover.png');

        $this->assertSame('Cover.png', $entry->name);
        $this->assertSame(Kind::Image, $entry->kind);
        $this->assertSame('image/png', $entry->mime);
    }

    #[Test]
    public function a_name_with_a_character_that_is_not_allowed_is_cleaned(): void
    {
        $entry = Folder::at('inbox')->addBytes('a/b.csv', 'a,b');

        $this->assertSame('b.csv', $entry->name);
    }

    #[Test]
    public function using_a_remote_item_with_an_id_that_is_not_a_connection_is_a_connection_not_found(): void
    {
        $this->expectException(\Cabinet\Exceptions\ConnectionNotFound::class);
        Folder::at('inbox')->useRemote('01nonexistent0000000000000', 'f1');
    }

    #[Test]
    public function a_source_that_fails_to_resolve_still_makes_the_entry(): void
    {
        \Cabinet\Facades\Cabinet::source(new FailingSource);
        $entry = Folder::at('inbox')->addUrl('fail://one');

        $this->assertSame('fail://one', $entry->external_id);
        $this->assertNull($entry->info()->title);
        $this->assertSame('fail', $entry->source);
    }

    #[Test]
    public function a_source_item_that_fails_to_resolve_is_not_refreshed(): void
    {
        \Cabinet\Facades\Cabinet::source(new FailingSource);
        $entry = Folder::at('inbox')->addUrl('fail://one');

        $this->assertFalse($entry->refreshInfo());
        $this->assertSame('fail://one', $entry->external_id);
    }

    #[Test]
    public function a_source_item_without_an_external_id_is_not_refreshed(): void
    {
        $entry = Folder::at('inbox')->addUrl('spotify:track:4uLU6hMCjMI75M1A2tKUQC');
        $entry->forceFill(['external_id' => null])->save();

        $this->assertFalse($this->fresh($entry)->refreshInfo());
    }

    #[Test]
    public function adding_a_record_of_a_model_without_a_morph_alias_is_refused(): void
    {
        // Without an enforced map, `getMorphClass()` is the class name, and the check of the
        // package is the one that refuses it.
        \Illuminate\Database\Eloquent\Relations\Relation::morphMap([], false);
        \Illuminate\Database\Eloquent\Relations\Relation::requireMorphMap(false);

        $this->expectException(\InvalidArgumentException::class);
        $this->expectExceptionMessage('has no morph alias');
        Folder::at('inbox')->addRecord(Unmapped::query()->create(['title' => 'A listing']));
    }

    #[Test]
    public function a_record_can_be_placed_and_refreshed(): void
    {
        $listing = Listing::query()->create(['title' => 'Sunny flat']);
        $entry = Folder::at('inbox')->addRecord($listing);

        $this->assertSame(Kind::Record, $entry->kind);
        $this->assertSame('Sunny flat', $entry->info()->title);
        $this->assertSame("/listings/{$listing->id}", $entry->info()->url);
        $this->assertTrue($entry->refreshInfo());

        // A record whose model is gone cannot be refreshed.
        $listing->delete();
        $this->assertFalse($this->fresh($entry)->refreshInfo());
    }

    #[Test]
    public function bytes_are_read_back_and_a_missing_file_reads_as_nothing(): void
    {
        $entry = Folder::at('inbox')->addBytes('a.txt', 'the bytes');
        $this->assertSame('the bytes', $entry->bytes());

        Storage::disk((string) $entry->disk)->delete((string) $entry->path);
        $this->assertFalse(Storage::disk((string) $entry->disk)->exists((string) $entry->path));
        // The bytes of a file that is gone read as nothing, not as an error.
        $this->assertSame('', $entry->bytes());
    }

    #[Test]
    public function the_variant_url_uses_the_made_file_when_the_routes_are_off(): void
    {
        config(['cabinet.routes' => false]);
        $contact = $this->acme();
        $entry = $contact->files(ContactFolder::Images)->addBytes('photo.png', self::png(64, 48));
        $made = $entry->makeVariant(\Cabinet\Tests\Fixtures\Variant::Thumb);

        $url = $this->fresh($entry)->url(\Cabinet\Tests\Fixtures\Variant::Thumb);
        $this->assertStringContainsString('thumb.webp', (string) $url);
        $this->assertNotNull($made['path']);
    }

    #[Test]
    public function an_entry_without_bytes_and_without_a_thumbnail_has_no_variant_url(): void
    {
        $entry = Folder::at('inbox')->addUrl('spotify:track:4uLU6hMCjMI75M1A2tKUQC');

        $this->assertNull($entry->url(\Cabinet\Tests\Fixtures\Variant::Thumb));
    }

    #[Test]
    public function a_duplicate_of_a_remote_file_without_bytes_is_refused(): void
    {
        $entry = new Entry;
        $entry->id = (new Entry)->newUniqueId();
        $entry->folder = 'archive';
        $entry->name = 'remote.pdf';
        $entry->kind = Kind::Pdf;
        $entry->source = 'graph';
        $entry->connection_id = '01nonexistent0000000000000';
        $entry->external_id = 'DRIVE:F1';
        $entry->save();

        $this->expectException(Rejected::class);
        $this->expectExceptionMessage('this remote file has no copy yet');
        $entry->duplicateTo('inbox');
    }

    #[Test]
    public function a_variant_of_a_file_that_is_not_an_image_is_null(): void
    {
        $entry = Folder::at('inbox')->addBytes('a.pdf', self::PDF);
        $this->assertNull($entry->makeVariant(\Cabinet\Tests\Fixtures\Variant::Thumb));

        // An image whose bytes are not readable cannot make a variant either.
        $broken = Folder::at('inbox')->addBytes('broken.png', 'not really a png');
        $this->assertNull($broken->makeVariant(\Cabinet\Tests\Fixtures\Variant::Thumb));
    }

    #[Test]
    public function a_variant_that_is_gone_from_the_disk_is_made_again(): void
    {
        $contact = $this->acme();
        $entry = $contact->files(ContactFolder::Images)->addBytes('photo.png', self::png(64, 48));
        $made = $entry->makeVariant(\Cabinet\Tests\Fixtures\Variant::Thumb);
        Storage::disk((string) $entry->disk)->delete($made['path']);

        $again = $this->fresh($entry)->makeVariant(\Cabinet\Tests\Fixtures\Variant::Thumb);
        $this->assertSame($made['path'], $again['path']);
        Storage::disk((string) $entry->disk)->assertExists($again['path']);
    }
}

/** A source whose items can be added but never resolved. */
final class FailingSource extends BaseSource
{
    public function name(): string
    {
        return 'fail';
    }

    public function kind(string $id): Kind
    {
        return Kind::Other;
    }

    public function parse(string $url): ?string
    {
        return str_starts_with($url, 'fail://') ? $url : null;
    }

    public function isValidId(string $id): bool
    {
        return str_starts_with($id, 'fail://');
    }

    public function resolve(string $id): \Cabinet\ExternalInfo
    {
        throw new \RuntimeException('the source is away');
    }

    public function preview(string $id, \Cabinet\ExternalInfo $info): \Cabinet\Preview
    {
        return \Cabinet\Preview::none();
    }
}
