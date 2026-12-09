<?php

namespace Cabinet\Tests\Feature;

use Cabinet\Folder;
use Cabinet\Kind;
use Cabinet\Models\Connection;
use Cabinet\Models\Entry;
use Cabinet\Models\Reference;
use Cabinet\Tests\Fixtures\Contact;
use Cabinet\Tests\Fixtures\ContactFolder;
use Cabinet\Tests\TestCase;
use Illuminate\Support\Facades\DB;
use Illuminate\Support\Facades\Storage;
use PHPUnit\Framework\Attributes\Test;

/** The model and controller paths that the ordinary tests do not reach. */
final class ModelEdgesTest extends TestCase
{
    #[Test]
    public function a_connection_can_be_marked_active_again(): void
    {
        $connection = Connection::query()->create([
            'connector' => 'sftp',
            'name' => 'Files',
            'mount' => 'connections/files',
            'state' => 'failed',
            'error' => 'the token is gone',
        ]);

        $connection->markActive();

        $this->assertSame('active', $connection->fresh()->state);
        $this->assertNull($connection->fresh()->error);
    }

    #[Test]
    public function the_data_of_a_connection_with_an_unknown_connector_has_no_capabilities(): void
    {
        $connection = Connection::query()->create([
            'connector' => 'gone',
            'name' => 'Files',
            'mount' => 'connections/files',
            'state' => 'active',
        ]);

        $this->assertSame([], $connection->data()['capabilities']);
    }

    #[Test]
    public function the_url_of_an_entry_on_a_disk_that_has_no_temporary_urls_falls_back(): void
    {
        config(['cabinet.routes' => false]);
        // A real local disk: it has no temporary URLs, so the URL falls back to the plain one.
        config(['filesystems.disks.plain' => ['driver' => 'local', 'root' => storage_path('app/plain')]]);
        Storage::forgetDisk('plain');
        $entry = Folder::at('inbox')->addBytes('a.txt', 'the bytes');
        $entry->forceFill(['disk' => 'plain'])->save();

        $url = $this->fresh($entry)->originalUrl();
        $this->assertStringContainsString('original.txt', $url);
    }

    #[Test]
    public function a_duplicate_that_fails_removes_the_files_it_wrote(): void
    {
        $contact = Contact::query()->create(['id' => 1, 'name' => 'Acme']);
        $entry = $contact->files(ContactFolder::Images)->addBytes('photo.png', self::png(8, 8));
        $entry->makeVariant(\Cabinet\Tests\Fixtures\Variant::Thumb);
        $entry = $this->fresh($entry);

        // A duplicate whose save fails: the copied file is removed again.
        Entry::saving(function (Entry $saving) use ($entry) {
            if ($saving->id !== $entry->id && $saving->folder === 'archive') {
                throw new \RuntimeException('the save failed');
            }
        });

        try {
            $entry->duplicateTo('archive');
            $this->fail('the duplicate should have failed');
        } catch (\RuntimeException $error) {
            $this->assertSame('the save failed', $error->getMessage());
        } finally {
            Entry::flushEventListeners();
        }

        $this->assertSame(0, Entry::query()->where('folder', 'archive')->count());
        $this->assertSame(1, Entry::query()->count());
    }

    #[Test]
    public function refreshing_an_entry_with_bytes_does_nothing(): void
    {
        $entry = Folder::at('inbox')->addBytes('a.txt', 'the bytes');

        $this->assertFalse($entry->refreshInfo());
        $this->assertFalse($this->fresh($entry)->refreshInfo());
    }

    #[Test]
    public function a_reference_that_is_gone_leaves_the_entry_alone(): void
    {
        $entry = Folder::at('inbox')->addBytes('a.txt', 'a');
        $reference = Reference::query()->create([
            'entry_id' => $entry->id,
            'model_type' => 'listing',
            'model_key' => '42',
            'role' => 'cover',
            'position' => 0,
        ]);

        // The model of the reference is gone: the entry can be deleted.
        $entry->delete();
        $this->assertSame(0, Reference::query()->count());
        $this->assertSame(0, Entry::query()->count());
        $this->assertNotSame('', $reference->id);
    }

    #[Test]
    public function the_files_of_a_download_with_a_name_that_is_not_ascii_are_named(): void
    {
        $entry = Folder::at('inbox')->addBytes('über.pdf', self::PDF);

        $this->get("/cabinet/entries/{$entry->id}/download")
            ->assertOk()
            ->assertHeader('content-disposition');
    }

    #[Test]
    public function a_folder_write_that_the_disk_refuses_is_an_error(): void
    {
        $contact = Contact::query()->create(['id' => 1, 'name' => 'Acme']);
        // A disk that cannot be written: a local disk whose root is a file.
        $file = storage_path('app/not-a-directory');
        @unlink($file);
        file_put_contents($file, 'x');
        Storage::fake('broken', ['driver' => 'local', 'root' => $file]);

        $this->expectException(\Throwable::class);
        $contact->files(ContactFolder::Signed)->addBytes('a.pdf', self::PDF);
    }
}
