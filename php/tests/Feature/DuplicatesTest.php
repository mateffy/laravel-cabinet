<?php

namespace Cabinet\Tests\Feature;

use Cabinet\Events\Duplicated;
use Cabinet\Exceptions\Rejected;
use Cabinet\Folder;
use Cabinet\Tests\Fixtures\ContactFolder;
use Cabinet\Tests\Fixtures\Contract;
use Cabinet\Tests\TestCase;
use Illuminate\Support\Facades\Event;
use Illuminate\Support\Facades\Http;
use Illuminate\Support\Facades\Storage;
use PHPUnit\Framework\Attributes\Test;

final class DuplicatesTest extends TestCase
{
    #[Test]
    public function a_duplicate_has_its_own_id_bytes_and_variants(): void
    {
        Event::fake([Duplicated::class]);
        $photo = $this->acme()->files(ContactFolder::Images)->addBytes('photo.png', self::png(120, 60));
        $photo->makeVariant('thumb');
        $photo->refresh();

        $copy = $photo->duplicateTo($this->globex()->files(ContactFolder::Images));
        $this->assertNotSame($photo->id, $copy->id);
        $this->assertSame('crm/contacts/2/images', $copy->folder);
        $this->assertSame("cabinet/{$copy->id}/original.png", $copy->path);
        $this->assertSame("cabinet/{$copy->id}/thumb.webp", $copy->variants['thumb']['path']);
        $this->assertSame($photo->checksum, $copy->checksum);
        $this->assertSame($photo->metadata, $copy->metadata);
        Storage::disk('local')->assertExists([$copy->path, $copy->variants['thumb']['path']]);
        $this->assertSame(Storage::disk('local')->get($photo->path), Storage::disk('local')->get($copy->path));
        Event::assertDispatched(Duplicated::class, fn (Duplicated $event) => $event->original->id === $photo->id && $event->duplicate->id === $copy->id);

        $photo->delete();
        Storage::disk('local')->assertExists($copy->path);
    }

    #[Test]
    public function a_duplicate_of_a_source_item_or_a_record_copies_the_row(): void
    {
        Http::fake();
        $link = Folder::at('inbox')->addUrl('https://example.com/a');
        $copy = $link->duplicateTo('archive');
        $this->assertSame(['link', 'https://example.com/a', null], [$copy->source, $copy->external_id, $copy->path]);
        $record = Folder::at('inbox')->addRecord(Contract::query()->create());
        $this->assertSame(['contract', '1'], [$record->duplicateTo('archive')->record_type, $record->record_key]);
    }

    #[Test]
    public function a_duplicate_checks_the_rules_of_its_folder(): void
    {
        $pdf = Folder::at('inbox')->addBytes('a.pdf', self::PDF);
        $this->assertThrows(fn () => $pdf->duplicateTo($this->acme()->files(ContactFolder::Images)), Rejected::class, 'this folder accepts image, not pdf');
    }

    #[Test]
    public function a_duplicate_on_another_disk_is_copied_there(): void
    {
        $pdf = Folder::at('inbox')->addBytes('offer.signed.pdf', self::PDF);
        $copy = $pdf->duplicateTo($this->acme()->files(ContactFolder::Signed));
        $this->assertSame('private', $copy->disk);
        $this->assertSame(self::PDF, Storage::disk('private')->get($copy->path));
    }

    #[Test]
    public function a_duplicate_of_a_remote_entry_is_a_local_entry(): void
    {
        $entry = Folder::at('inbox')->addBytes('front.jpg', self::png(4, 4));
        $entry->forceFill(['source' => 'graph', 'connection_id' => '01jf8q0000000000000000000a', 'external_id' => '01ABC', 'sync_state' => 'ready', 'version' => 'c1'])->save();
        $this->assertSame(['state' => 'ready', 'connection' => '01jf8q0000000000000000000a', 'synced_at' => null, 'version' => 'c1', 'error' => null], $entry->data()['sync']);
        $copy = $entry->duplicateTo('archive');
        $this->assertSame(['disk', null, null, null], [$copy->source, $copy->connection_id, $copy->external_id, $copy->sync_state]);
        $this->assertNull($copy->data()['sync']);
    }
}
