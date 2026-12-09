<?php

namespace Cabinet\Tests\Feature;

use Cabinet\Events\Added;
use Cabinet\Events\Adding;
use Cabinet\Events\Deleted;
use Cabinet\Events\Deleting;
use Cabinet\Events\FolderCreated;
use Cabinet\Events\FolderDeleted;
use Cabinet\Events\FolderUpdated;
use Cabinet\Events\Updated;
use Cabinet\Events\Updating;
use Cabinet\Events\VariantMade;
use Cabinet\Exceptions\Rejected;
use Cabinet\Folder;
use Cabinet\Models\Entry;
use Cabinet\Tests\Fixtures\ContactFolder;
use Cabinet\Tests\TestCase;
use Illuminate\Support\Facades\Event;
use PHPUnit\Framework\Attributes\Test;

final class EventsTest extends TestCase
{
    #[Test]
    public function adding_can_reject_and_change_the_entry(): void
    {
        Event::listen(Adding::class, function (Adding $event) {
            if (str_ends_with($event->name, '.exe')) {
                $event->reject('programs are not allowed');
            }
            $event->setName(strtolower($event->name));
            $event->setFolder('inbox/sorted');
            $event->setAppMetadata(['by' => 'listener']);
        });
        $this->assertThrows(fn () => Folder::at('inbox')->addBytes('setup.exe', 'MZ'), Rejected::class, 'programs are not allowed');
        $this->postJson('/cabinet/links', ['folder' => 'inbox', 'url' => 'https://example.com', 'name' => 'Example.COM'])
            ->assertCreated()->assertJsonPath('entry.name', 'example.com')->assertJsonPath('entry.folder', 'inbox/sorted');
        $entry = Folder::at('inbox')->addBytes('Notes.TXT', 'x');
        $this->assertSame(['notes.txt', 'inbox/sorted', ['by' => 'listener']], [$entry->name, $entry->folder, $entry->metadata['app']]);
        $this->postJson('/cabinet/entries', ['folder' => 'inbox', 'file' => \Illuminate\Http\UploadedFile::fake()->createWithContent('virus.exe', 'MZ')])
            ->assertUnprocessable()->assertExactJson(['message' => 'programs are not allowed']);
    }

    #[Test]
    public function the_rules_of_the_folder_that_a_listener_chooses_apply(): void
    {
        Event::listen(Adding::class, fn (Adding $event) => $event->setFolder($this->acme()->files(ContactFolder::Images)->path()));
        $this->assertThrows(fn () => Folder::at('inbox')->addBytes('a.pdf', self::PDF), Rejected::class, 'this folder accepts image, not pdf');
    }

    #[Test]
    public function updates_and_deletes_can_be_rejected(): void
    {
        $entry = Folder::at('inbox')->addBytes('a.txt', 'a');
        Event::listen(Updating::class, function (Updating $event) {
            if ($event->name === 'locked.txt') {
                $event->reject('this name is taken');
            }
            if ($event->folder->value() === 'outbox') {
                $event->setFolder('outbox/checked');
            }
        });
        Event::listen(Deleting::class, fn (Deleting $event) => $event->reject('keep it'));
        $this->patchJson("/cabinet/entries/{$entry->id}", ['name' => 'locked.txt'])->assertUnprocessable()->assertExactJson(['message' => 'this name is taken']);
        $this->patchJson("/cabinet/entries/{$entry->id}", ['folder' => 'outbox'])->assertOk()->assertJsonPath('folder', 'outbox/checked');
        $this->deleteJson("/cabinet/entries/{$entry->id}")->assertUnprocessable()->assertExactJson(['message' => 'keep it']);
        $this->assertNotNull(Entry::query()->find($entry->id));
    }

    #[Test]
    public function after_events_are_laravel_events(): void
    {
        Event::fake([Added::class, Updated::class, Deleted::class, FolderCreated::class, FolderUpdated::class, FolderDeleted::class, VariantMade::class]);
        $folder = Folder::root()->create('projects');
        $entry = $folder->addBytes('a.png', self::png(10, 10));
        $entry->rename('b.png');
        $entry->makeVariant('thumb');
        $folder->rename('work');
        $entry->refresh()->delete();
        $folder->delete();

        Event::assertDispatched(FolderCreated::class, fn ($event) => $event->path->value() === 'projects');
        Event::assertDispatched(Added::class, fn ($event) => $event->entry->is($entry));
        Event::assertDispatched(Updated::class, fn ($event) => $event->entry->is($entry));
        Event::assertDispatched(VariantMade::class, fn ($event) => $event->entry_id === $entry->id && $event->variant === 'thumb' && $event->path === "cabinet/{$entry->id}/thumb.webp");
        Event::assertDispatched(FolderUpdated::class, fn ($event) => [$event->from->value(), $event->path->value()] === ['projects', 'work']);
        Event::assertDispatched(Deleted::class);
        Event::assertDispatched(FolderDeleted::class);
    }
}
