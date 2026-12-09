<?php

namespace Cabinet\Tests\Feature;

use Cabinet\Folder;
use Cabinet\Models\Entry;
use Cabinet\Tests\Fixtures\ContactFolder;
use Cabinet\Tests\Fixtures\Contract;
use Cabinet\Tests\Fixtures\Listing;
use Cabinet\Tests\Fixtures\ListingRef;
use Cabinet\Tests\TestCase;
use Illuminate\Http\UploadedFile;
use Illuminate\Support\Facades\Storage;
use PHPUnit\Framework\Attributes\Test;

final class HttpTest extends TestCase
{
    #[Test]
    public function it_lists_a_folder_as_json(): void
    {
        $this->acme()->files(ContactFolder::Documents)->addBytes('offer.pdf', self::PDF);

        $this->getJson('/cabinet/folders?path=crm/contacts/1/documents')
            ->assertOk()
            ->assertJson([
                'folder' => ['path' => 'crm/contacts/1/documents', 'label' => 'Contracts & letters', 'kind' => 'fixed', 'editable' => false],
                'breadcrumbs' => [['label' => 'Files'], ['label' => 'Crm'], ['label' => 'Contacts'], ['label' => 'Acme Corp'], ['label' => 'Contracts & letters']],
                'entries' => [['name' => 'offer.pdf', 'kind' => 'pdf', 'source' => 'disk', 'mime' => 'application/pdf', 'preview' => ['type' => 'pdf']]],
                'rules' => ['accepts' => ['pdf', 'document', 'text'], 'max_bytes' => 1048576],
                'remote' => [],
                'cursor' => null,
            ])
            ->assertJsonPath('actions.0', [
                'name' => 'download', 'label' => 'Download', 'icon' => 'download', 'kinds' => [], 'sources' => ['disk'],
                'many' => false, 'confirm' => null, 'danger' => false, 'input' => [],
            ]);
        $this->getJson('/cabinet/folders?path=crm/contacts/1/documents&search=nothing')->assertOk()->assertJsonCount(0, 'entries');
        $this->getJson('/cabinet/folders?path=nowhere')->assertNotFound()->assertExactJson(['message' => 'no folder `nowhere`']);
        $this->getJson('/cabinet/folders?path=a/../b')->assertUnprocessable()
            ->assertExactJson(['message' => 'the path `a/../b` is not valid: it has a `.` or `..` segment']);
    }

    #[Test]
    public function it_uploads_into_a_folder(): void
    {
        $this->acme();
        $this->post('/cabinet/entries', ['folder' => 'crm/contacts/1/images', 'file' => UploadedFile::fake()->createWithContent('photo.png', self::png(32, 16))], ['Accept' => 'application/json'])
            ->assertCreated()
            ->assertJson(['entry' => ['name' => 'photo.png', 'kind' => 'image', 'folder' => 'crm/contacts/1/images', 'mime' => 'image/png'], 'replaced' => []]);
        $this->assertCount(1, $this->acme()->files(ContactFolder::Images)->entries());

        $this->post('/cabinet/entries', ['folder' => 'crm/contacts/1/images', 'file' => UploadedFile::fake()->createWithContent('offer.pdf', self::PDF)], ['Accept' => 'application/json'])
            ->assertUnprocessable()
            ->assertExactJson(['message' => 'this folder accepts image, not pdf']);
        $this->post('/cabinet/entries', ['folder' => 'inbox'], ['Accept' => 'application/json'])
            ->assertUnprocessable()
            ->assertJsonStructure(['message', 'errors' => ['file']]);
    }

    #[Test]
    public function uploads_are_limited_by_the_configuration(): void
    {
        config(['cabinet.max_upload_megabytes' => 1]);
        $this->post('/cabinet/entries', ['folder' => 'inbox', 'file' => UploadedFile::fake()->create('big.bin', 2048)], ['Accept' => 'application/json'])
            ->assertUnprocessable()
            ->assertJsonValidationErrors('file');
    }

    #[Test]
    public function it_adds_links_and_manages_entries(): void
    {
        $created = $this->postJson('/cabinet/links', ['folder' => 'shared/music', 'url' => 'spotify:track:4uLU6hMCjMI75M1A2tKUQC'])
            ->assertCreated()
            ->assertJsonPath('entry.kind', 'audio');
        $id = $created->json('entry.id');

        $this->patchJson("/cabinet/entries/{$id}", ['name' => 'Favourite song'])->assertOk()->assertJsonPath('name', 'Favourite song');
        $this->postJson("/cabinet/entries/{$id}/duplicates", ['folder' => 'crm/contacts/1'])
            ->assertCreated()
            ->assertJsonPath('folder', 'crm/contacts/1')
            ->assertJsonPath('name', 'Favourite song');
        $this->postJson("/cabinet/entries/{$id}/duplicates")->assertCreated()->assertJsonPath('folder', 'shared/music');
        $this->getJson("/cabinet/entries/{$id}")->assertOk()->assertJsonPath('entry.id', $id)->assertJsonPath('references', []);
        $this->deleteJson("/cabinet/entries/{$id}")->assertNoContent();
        $this->getJson("/cabinet/entries/{$id}")->assertNotFound()->assertExactJson(['message' => "no entry `{$id}`"]);
        $this->postJson('/cabinet/links', ['folder' => '', 'url' => 'javascript:alert(1)'])->assertUnprocessable();
    }

    #[Test]
    public function it_moves_and_reorders_entries(): void
    {
        $a = Folder::at('inbox')->addBytes('a.txt', 'a');
        $b = Folder::at('inbox')->addBytes('b.txt', 'b');
        $this->patchJson("/cabinet/entries/{$b->id}", ['position' => 0])->assertOk()->assertJsonPath('position', 0);
        $this->assertSame(['b.txt', 'a.txt'], Folder::at('inbox')->entries()->pluck('name')->all());
        $this->patchJson("/cabinet/entries/{$a->id}", ['to_root' => true])->assertOk()->assertJsonPath('folder', '');
        $this->patchJson("/cabinet/entries/{$a->id}", ['folder' => 'archive/2026'])->assertOk()->assertJsonPath('folder', 'archive/2026');
    }

    #[Test]
    public function it_creates_renames_moves_and_deletes_folders(): void
    {
        $this->acme();
        $this->postJson('/cabinet/folders', ['parent' => 'crm/contacts/1/images', 'name' => 'Site visit'])
            ->assertCreated()
            ->assertExactJson(['path' => 'crm/contacts/1/images/Site visit', 'name' => 'Site visit', 'label' => 'Site visit', 'kind' => 'dynamic', 'editable' => true]);
        $this->patchJson('/cabinet/folders', ['path' => 'crm/contacts/1/images/Site visit', 'name' => 'Visit'])
            ->assertOk()
            ->assertJsonPath('path', 'crm/contacts/1/images/Visit');
        $this->patchJson('/cabinet/folders', ['path' => 'crm/contacts/1/images', 'name' => 'Pictures'])
            ->assertForbidden()
            ->assertExactJson(['message' => 'the folder `crm/contacts/1/images` is fixed in code']);
        $this->postJson('/cabinet/folders', ['parent' => '', 'name' => 'archive'])->assertCreated();
        $this->patchJson('/cabinet/folders', ['path' => 'crm/contacts/1/images/Visit', 'parent' => 'archive'])
            ->assertOk()
            ->assertJsonPath('path', 'archive/Visit');
        $this->patchJson('/cabinet/folders', ['path' => 'archive/Visit', 'parent' => 'crm/contacts/1/images'])->assertOk();
        Folder::at('archive')->create('pdfs')->addBytes('a.pdf', self::PDF);
        $this->patchJson('/cabinet/folders', ['path' => 'archive/pdfs', 'parent' => 'crm/contacts/1/images'])
            ->assertUnprocessable()
            ->assertExactJson(['message' => '`a.pdf`: this folder accepts image, not pdf']);
        $this->postJson('/cabinet/folders', ['parent' => '', 'name' => 'inbox'])->assertCreated();
        $this->patchJson('/cabinet/folders', ['path' => 'inbox', 'parent' => 'archive'])->assertOk()->assertJsonPath('path', 'archive/inbox');
        $this->postJson('/cabinet/folders', ['parent' => '', 'name' => 'archive'])->assertStatus(409);
        $this->deleteJson('/cabinet/folders', ['path' => 'crm/contacts/1/images/Visit'])->assertNoContent();
        $this->deleteJson('/cabinet/folders?path=archive')->assertNoContent();
        $this->deleteJson('/cabinet/folders')->assertForbidden()->assertExactJson(['message' => 'the folder `` is fixed in code']);
    }

    #[Test]
    public function it_serves_files_inline_and_as_downloads(): void
    {
        $pdf = $this->acme()->files(ContactFolder::Documents)->addBytes('offer.pdf', self::PDF);
        $this->get("/cabinet/entries/{$pdf->id}/content")->assertOk()->assertHeader('content-type', 'application/pdf');
        $download = $this->get("/cabinet/entries/{$pdf->id}/download")->assertOk();
        $this->assertStringContainsString('attachment', $download->headers->get('content-disposition'));
        $this->assertStringContainsString('offer.pdf', $download->headers->get('content-disposition'));

        $svg = Folder::at('uploads')->addBytes('logo.svg', "<svg xmlns='http://www.w3.org/2000/svg'><script>alert(1)</script></svg>");
        $this->get("/cabinet/entries/{$svg->id}/content")->assertOk()->assertHeader('content-type', 'application/octet-stream');

        $link = Folder::at('uploads')->addUrl('https://example.com');
        $this->getJson("/cabinet/entries/{$link->id}/content")->assertNotFound();
    }

    #[Test]
    public function it_makes_variants_on_the_first_request(): void
    {
        $photo = $this->acme()->files(ContactFolder::Images)->addBytes('photo.png', self::png(120, 60));
        $this->get("/cabinet/entries/{$photo->id}/variants/thumb")->assertOk()->assertHeader('content-type', 'image/webp');

        $thumb = $this->fresh($photo)->variants['thumb'];
        $this->assertSame([64, 64], [$thumb['width'], $thumb['height']]);
        $this->assertSame("cabinet/{$photo->id}/thumb.webp", $thumb['path']);
        $this->assertSame('image/webp', $thumb['mime']);
        $this->assertSame(120, $this->fresh($photo)->metadata['width']);

        $this->get("/cabinet/entries/{$photo->id}/variants/card")->assertOk()->assertHeader('content-type', 'image/jpeg');
        $this->getJson("/cabinet/entries/{$photo->id}/variants/huge")->assertNotFound()->assertExactJson(['message' => 'no variant `huge`']);

        $this->deleteJson("/cabinet/entries/{$photo->id}")->assertNoContent();
        Storage::disk('local')->assertMissing($thumb['path']);
    }

    #[Test]
    public function the_authorizer_decides(): void
    {
        $secret = Folder::at('secret')->addBytes('plans.txt', 'top');
        $this->getJson('/cabinet/folders?path=secret')->assertForbidden()->assertExactJson(['message' => 'this action is not allowed']);
        $this->getJson("/cabinet/entries/{$secret->id}/content")->assertForbidden();
        $this->deleteJson("/cabinet/entries/{$secret->id}")->assertForbidden();
        $this->postJson('/cabinet/folders', ['parent' => 'secret', 'name' => 'more'])->assertForbidden();

        $public = Folder::at('inbox')->addBytes('note.txt', 'hi');
        $this->patchJson("/cabinet/entries/{$public->id}", ['folder' => 'secret'])->assertForbidden();
        $this->postJson("/cabinet/entries/{$public->id}/duplicates", ['folder' => 'secret'])->assertForbidden();
        $this->postJson('/cabinet/actions/delete', ['entries' => [$secret->id]])->assertForbidden();
    }

    #[Test]
    public function entry_details_list_the_references(): void
    {
        $photo = $this->acme()->files(ContactFolder::Images)->addBytes('photo.png', self::png(8, 8));
        $listing = Listing::query()->create(['title' => 'Sunny flat']);
        $listing->references(ListingRef::Cover)->attach($photo);
        $listing->references(ListingRef::Gallery)->attach($photo);

        $this->getJson("/cabinet/entries/{$photo->id}")->assertOk()->assertExactJson([
            'entry' => json_decode(json_encode($photo->data()), true),
            'references' => [
                ['model_type' => 'listing', 'model_key' => (string) $listing->id, 'role' => 'cover', 'position' => 0, 'title' => 'Sunny flat', 'url' => "/listings/{$listing->id}"],
                ['model_type' => 'listing', 'model_key' => (string) $listing->id, 'role' => 'gallery', 'position' => 0, 'title' => 'Sunny flat', 'url' => "/listings/{$listing->id}"],
            ],
        ]);
    }

    #[Test]
    public function deleting_a_restricted_entry_is_a_conflict(): void
    {
        $pdf = Folder::at('inbox')->addBytes('contract.pdf', self::PDF);
        $listing = Listing::query()->create(['title' => 'Sunny flat']);
        $listing->references(ListingRef::Contract)->attach($pdf);
        $this->deleteJson("/cabinet/entries/{$pdf->id}")->assertStatus(409)->assertExactJson(['message' => 'this entry is used by Sunny flat as contract']);
        $this->assertNotNull(Entry::query()->find($pdf->id));
    }

    #[Test]
    public function records_link_to_their_model(): void
    {
        $entry = Folder::at('inbox')->addRecord(Contract::query()->create());
        $this->getJson("/cabinet/entries/{$entry->id}")->assertOk()
            ->assertJsonPath('entry.kind', 'record')
            ->assertJsonPath('entry.url', '/contracts/1')
            ->assertJsonPath('entry.info', ['title' => 'Contract #1', 'author' => null, 'thumbnail' => null, 'duration' => null, 'url' => '/contracts/1']);
    }
}
