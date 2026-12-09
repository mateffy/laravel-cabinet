<?php

namespace Cabinet\Tests\Feature;

use Cabinet\Events\Referenced;
use Cabinet\Events\Referencing;
use Cabinet\Events\Unreferenced;
use Cabinet\Exceptions\EntryInUse;
use Cabinet\Exceptions\EntryNotFound;
use Cabinet\Exceptions\Rejected;
use Cabinet\Folder;
use Cabinet\Models\Entry;
use Cabinet\Models\Reference;
use Cabinet\Tests\Fixtures\Contact;
use Cabinet\Tests\Fixtures\Listing;
use Cabinet\Tests\Fixtures\ListingRef;
use Cabinet\Tests\Fixtures\Variant;
use Cabinet\Tests\TestCase;
use Illuminate\Support\Facades\DB;
use Illuminate\Support\Facades\Event;
use PHPUnit\Framework\Attributes\Test;

final class ReferencesTest extends TestCase
{
    private function listing(): Listing
    {
        return Listing::query()->create(['title' => 'Sunny flat']);
    }

    private function photo(string $name = 'photo.png'): Entry
    {
        return Folder::at('photos')->addBytes($name, self::png(8, 8));
    }

    #[Test]
    public function a_one_role_replaces_its_entry(): void
    {
        $listing = $this->listing();
        [$a, $b] = [$this->photo('a.png'), $this->photo('b.png')];
        $listing->references(ListingRef::Cover)->attach($a);
        $listing->references(ListingRef::Cover)->attach($b);
        $this->assertSame([$b->id], $listing->references(ListingRef::Cover)->ids());
        $this->assertSame($b->id, $listing->references(ListingRef::Cover)->first()->id);
        $this->assertSame("/cabinet/entries/{$b->id}/variants/thumb", $listing->references(ListingRef::Cover)->firstUrl(Variant::Thumb));
        $this->assertSame('photos', $this->fresh($b)->folder);
    }

    #[Test]
    public function a_list_role_appends_and_keeps_entries_in_place(): void
    {
        $listing = $this->listing();
        [$a, $b, $c] = [$this->photo('a.png'), $this->photo('b.png'), $this->photo('c.png')];
        $gallery = $listing->references(ListingRef::Gallery);
        $gallery->attach($a);
        $gallery->attach($b);
        $gallery->attach($a);
        $this->assertSame([$a->id, $b->id], $gallery->ids());
        $gallery->sync([$c->id, $a->id]);
        $this->assertSame([$c->id, $a->id], $gallery->ids());
        $this->assertSame(['c.png', 'a.png'], $gallery->entries()->pluck('name')->all());
        $this->assertSame([0, 1], Reference::query()->orderBy('position')->pluck('position')->all());
        $gallery->detach($c);
        $this->assertSame([$a->id], $gallery->ids());
    }

    #[Test]
    public function roles_check_their_rules_and_limits(): void
    {
        $listing = $this->listing();
        $pdf = Folder::at('docs')->addBytes('a.pdf', self::PDF);
        $this->assertThrows(fn () => $listing->references(ListingRef::Cover)->attach($pdf), Rejected::class, 'this folder accepts image, not pdf');
        $photos = [$this->photo('a.png'), $this->photo('b.png'), $this->photo('c.png'), $this->photo('d.png')];
        $this->assertThrows(fn () => $listing->references(ListingRef::Gallery)->sync($photos), Rejected::class, 'the role gallery holds at most 3 entries');
        $this->assertThrows(fn () => $listing->references(ListingRef::Cover)->sync([$photos[0], $photos[1]]), Rejected::class, 'the role cover holds at most 1 entries');
        $this->assertThrows(fn () => $listing->references(ListingRef::Gallery)->sync(['01nonexistent0000000000000']), EntryNotFound::class);
        $this->assertSame(0, Reference::query()->count());
    }

    #[Test]
    public function rows_store_the_morph_alias_and_the_role(): void
    {
        $listing = $this->listing();
        $photo = $this->photo();
        $listing->references(ListingRef::Gallery)->attach($photo);
        $row = DB::table('cabinet_references')->first();
        $this->assertSame(['listing', (string) $listing->id, 'gallery', 0, $photo->id], [$row->model_type, $row->model_key, $row->role, $row->position, $row->entry_id]);
        $this->assertIsInt($row->created_at);
        $this->assertMatchesRegularExpression('/^[0-9a-z]{26}$/', $row->id);
    }

    #[Test]
    public function string_roles_are_lists_without_rules(): void
    {
        $listing = $this->listing();
        $pdf = Folder::at('docs')->addBytes('a.pdf', self::PDF);
        $listing->references('attachments')->attach($pdf);
        $listing->references('gallery')->attach($this->photo());
        $this->assertSame([$pdf->id], $listing->references('attachments')->ids());
        $this->assertThrows(fn () => $listing->references('gallery')->attach($pdf), Rejected::class);
    }

    #[Test]
    public function deleting_an_entry_with_a_restrict_reference_is_refused(): void
    {
        $listing = $this->listing();
        $pdf = Folder::at('docs')->addBytes('contract.pdf', self::PDF);
        $listing->references(ListingRef::Contract)->attach($pdf);
        $this->assertThrows(fn () => $pdf->delete(), EntryInUse::class, 'this entry is used by Sunny flat as contract');
        $this->assertThrows(fn () => Folder::at('docs')->delete(), EntryInUse::class);
        $this->assertNotNull(Entry::query()->find($pdf->id));

        $listing->references(ListingRef::Contract)->clear();
        $pdf->delete();
        $this->assertNull(Entry::query()->find($pdf->id));
    }

    #[Test]
    public function a_restrict_reference_of_a_model_that_is_gone_does_not_block(): void
    {
        $listing = $this->listing();
        $pdf = Folder::at('docs')->addBytes('contract.pdf', self::PDF);
        $listing->references(ListingRef::Contract)->attach($pdf);
        Listing::query()->whereKey($listing->id)->delete();
        $pdf->delete();
        $this->assertSame(0, Reference::query()->count());
    }

    #[Test]
    public function deleting_an_entry_removes_its_detach_references(): void
    {
        Event::fake([Unreferenced::class]);
        $listing = $this->listing();
        $photo = $this->photo();
        $listing->references(ListingRef::Gallery)->attach($photo);
        $photo->delete();
        $this->assertSame([], $listing->references(ListingRef::Gallery)->ids());
        Event::assertDispatched(Unreferenced::class);
    }

    #[Test]
    public function deleting_a_model_removes_its_references(): void
    {
        $listing = $this->listing();
        $photo = $this->photo();
        $listing->references(ListingRef::Gallery)->attach($photo);
        $listing->delete();
        $this->assertSame(0, Reference::query()->count());
        $this->assertNotNull(Entry::query()->find($photo->id));
    }

    #[Test]
    public function the_entry_knows_where_it_is_used(): void
    {
        $listing = $this->listing();
        $photo = $this->photo();
        $listing->references(ListingRef::Cover)->attach($photo);
        $this->assertSame(['cover'], $photo->references()->pluck('role')->all());
    }

    #[Test]
    public function referencing_can_be_rejected_and_is_announced(): void
    {
        Event::listen(Referencing::class, function (Referencing $event) {
            if ($event->entry->name === 'blocked.png') {
                $event->reject('this photo is blocked');
            }
        });
        $referenced = [];
        Event::listen(Referenced::class, function (Referenced $event) use (&$referenced) {
            $referenced[] = $event->reference->role;
        });
        $listing = $this->listing();
        $this->assertThrows(fn () => $listing->references(ListingRef::Gallery)->attach($this->photo('blocked.png')), Rejected::class, 'this photo is blocked');
        $listing->references(ListingRef::Gallery)->attach($this->photo('fine.png'));
        $this->assertSame(['gallery'], $referenced);
    }

    #[Test]
    public function models_without_a_morph_alias_cannot_have_references(): void
    {
        $model = new class extends Listing {};
        $model->id = 1;
        $this->assertThrows(fn () => $model->references(ListingRef::Cover), \Illuminate\Database\ClassMorphViolationException::class);
    }

    #[Test]
    public function contacts_are_not_references(): void
    {
        $this->assertFalse(is_subclass_of(Contact::class, \Cabinet\HasReferences::class));
    }
}
