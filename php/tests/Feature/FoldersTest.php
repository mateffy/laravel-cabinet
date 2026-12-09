<?php

namespace Cabinet\Tests\Feature;

use Cabinet\Exceptions\Conflict;
use Cabinet\Exceptions\FixedFolder;
use Cabinet\Exceptions\FolderNotFound;
use Cabinet\Exceptions\Rejected;
use Cabinet\Folder;
use Cabinet\Kind;
use Cabinet\Models\Entry;
use Cabinet\Rules;
use Cabinet\Tests\Fixtures\ContactFolder;
use Cabinet\Tests\TestCase;
use Illuminate\Support\Facades\Storage;
use PHPUnit\Framework\Attributes\Test;

final class FoldersTest extends TestCase
{
    #[Test]
    public function the_root_lists_the_way_to_fixed_folders(): void
    {
        $root = Folder::root()->list();
        $this->assertSame([['crm', 'structure'], ['shared', 'structure']], array_map(fn ($folder) => [$folder['name'], $folder['kind']], $root['folders']));
        $this->assertSame([['path' => '', 'label' => 'Files']], $root['breadcrumbs']);
        $this->assertSame(['path' => '', 'name' => '', 'label' => 'Files', 'kind' => 'structure', 'editable' => false], $root['folder']);
    }

    #[Test]
    public function model_folders_have_labels_and_fixed_folders(): void
    {
        $acme = $this->acme();
        $this->globex();
        $contacts = Folder::at('crm/contacts')->list();
        $this->assertSame(['Acme Corp', 'Globex'], array_column($contacts['folders'], 'label'));
        $this->assertSame(['model', 'model'], array_column($contacts['folders'], 'kind'));

        $listing = $acme->folder()->list();
        $this->assertSame('Acme Corp', $listing['folder']['label']);
        $this->assertSame(['Files', 'Crm', 'Contacts', 'Acme Corp'], array_column($listing['breadcrumbs'], 'label'));
        $this->assertSame(
            [['Images', false], ['Contracts & letters', false], ['Videos', false], ['Avatar', false], ['Signed', false]],
            array_map(fn ($folder) => [$folder['label'], $folder['editable']], $listing['folders']),
        );

        $images = $acme->files(ContactFolder::Images);
        $this->assertSame('crm/contacts/1/images', $images->path()->value());
        $this->assertSame(['thumb', 'card'], $images->list()['rules']['variants']);
    }

    #[Test]
    public function unknown_folders_are_not_found(): void
    {
        $this->expectException(FolderNotFound::class);
        $this->expectExceptionMessage('no folder `nowhere`');
        Folder::at('nowhere')->list();
    }

    #[Test]
    public function user_folders_nest_inside_fixed_ones_and_inherit_their_rules(): void
    {
        $images = $this->acme()->files(ContactFolder::Images);
        $trip = $images->create('Site visit');
        $day = $trip->create('Day 1');
        $this->assertSame('crm/contacts/1/images/Site visit/Day 1', $day->path()->value());

        $listing = $images->list();
        $this->assertCount(1, $listing['folders']);
        $this->assertTrue($listing['folders'][0]['editable']);
        $this->assertSame('dynamic', $listing['folders'][0]['kind']);

        $day->addBytes('photo.png', self::png(8, 8));
        $this->assertThrows(fn () => $day->addBytes('contract.pdf', self::PDF), Rejected::class, 'this folder accepts image, not pdf');
        $this->assertThrows(fn () => $images->create('Site visit'), Conflict::class, 'a folder `crm/contacts/1/images/Site visit` already exists');
    }

    #[Test]
    public function user_folders_narrow_but_never_widen(): void
    {
        $documents = $this->acme()->files(ContactFolder::Documents);
        $pdfs = $documents->create('PDFs only', Rules::make(accepts: [Kind::Pdf]));
        $pdfs->addBytes('a.pdf', self::PDF);
        $this->assertThrows(fn () => $pdfs->addBytes('notes.txt', 'hello'), Rejected::class);

        $wider = $documents->create('Anything', Rules::make(accepts: [Kind::Image]));
        $this->assertThrows(fn () => $wider->addBytes('photo.png', self::png(4, 4)), Rejected::class);
        $this->assertSame(['accepts' => ['pdf'], 'sources' => [], 'max_bytes' => null, 'single' => false, 'variants' => []], \Cabinet\Models\Folder::query()->find($pdfs->path()->value())->rules);
    }

    #[Test]
    public function renaming_and_moving_a_folder_moves_everything_inside(): void
    {
        $alpha = Folder::root()->create('projects')->create('alpha');
        $notes = $alpha->create('notes');
        $entry = $notes->addBytes('todo.txt', 'ship it');

        $alpha->rename('beta');
        $this->assertSame('projects/beta', $alpha->path()->value());
        $this->assertSame('projects/beta/notes', $this->fresh($entry)->folder);
        $this->assertContains('beta', array_column(Folder::at('projects')->list()['folders'], 'name'));

        $archive = Folder::root()->create('archive');
        $alpha->moveTo($archive);
        $this->assertSame('archive/beta/notes', $this->fresh($entry)->folder);
        $this->assertSame('archive/beta', \Cabinet\Models\Folder::query()->find('archive/beta/notes')->parent);

        $this->assertThrows(fn () => Folder::at('archive/beta')->moveTo('archive/beta/notes'), Conflict::class, "a folder can't move into itself");
    }

    #[Test]
    public function folder_paths_compare_case_sensitively(): void
    {
        $upper = Folder::root()->create('Reports');
        $upper->create('Q1')->addBytes('a.txt', 'a');
        $lower = Folder::root()->create('reports');
        $lower->addBytes('b.txt', 'b');
        $upper->delete();
        $this->assertCount(1, $lower->entries());
        $this->assertSame(0, Entry::query()->where('folder', 'Reports/Q1')->count());
    }

    #[Test]
    public function fixed_and_model_folders_cannot_be_renamed_or_deleted(): void
    {
        $acme = $this->acme();
        $this->assertThrows(fn () => $acme->files(ContactFolder::Images)->rename('pictures'), FixedFolder::class, 'the folder `crm/contacts/1/images` is fixed in code');
        $this->assertThrows(fn () => $acme->folder()->delete(), FixedFolder::class);
        $this->assertThrows(fn () => Folder::at('crm')->delete(), FixedFolder::class);
    }

    #[Test]
    public function moving_a_folder_checks_the_rules_of_its_new_place(): void
    {
        $inbox = Folder::root()->create('inbox');
        $inbox->addBytes('contract.pdf', self::PDF);
        $this->assertThrows(
            fn () => $inbox->moveTo($this->acme()->files(ContactFolder::Images)),
            Rejected::class,
            '`contract.pdf`: this folder accepts image, not pdf',
        );
    }

    #[Test]
    public function deleting_a_folder_deletes_its_entries_and_files(): void
    {
        $scratch = Folder::root()->create('scratch');
        $entry = $scratch->create('deep')->addBytes('a.txt', 'a');
        Storage::disk('local')->assertExists($entry->path);

        $scratch->delete();
        Storage::disk('local')->assertMissing($entry->path);
        $this->assertNull(Entry::query()->find($entry->id));
        $this->assertThrows(fn () => Folder::at('scratch')->list(), FolderNotFound::class);
        $this->assertSame(0, \Cabinet\Models\Folder::query()->count());
    }

    #[Test]
    public function code_can_add_to_folders_that_no_one_created(): void
    {
        Folder::at('reports/2026/q1')->addBytes('summary.txt', 'fine');
        $root = Folder::root()->list();
        $this->assertContains(['reports', true], array_map(fn ($folder) => [$folder['name'], $folder['editable']], $root['folders']));
        $this->assertSame('2026', Folder::at('reports')->list()['folders'][0]['name']);
    }

    #[Test]
    public function folders_for_feeds_are_reserved(): void
    {
        $this->assertThrows(fn () => Folder::root()->create('@recent'), \Cabinet\Exceptions\InvalidPath::class, 'a segment that starts with `@` is reserved');
        $this->assertThrows(fn () => Folder::at('teams/@recent')->addBytes('a.txt', 'a'), \Cabinet\Exceptions\InvalidPath::class);
    }

    #[Test]
    public function a_fixed_folder_can_have_its_own_disk_and_check(): void
    {
        $signed = $this->acme()->files(ContactFolder::Signed);
        $this->assertThrows(fn () => $signed->addBytes('offer.pdf', self::PDF), Rejected::class, 'this folder accepts signed PDFs only');
        $entry = $signed->create('2026')->addBytes('offer.signed.pdf', self::PDF);
        $this->assertSame('private', $entry->disk);
        Storage::disk('private')->assertExists($entry->path);
    }
}
