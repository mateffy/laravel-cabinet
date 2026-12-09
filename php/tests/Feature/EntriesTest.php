<?php

namespace Cabinet\Tests\Feature;

use Cabinet\Contents;
use Cabinet\Exceptions\Rejected;
use Cabinet\Exceptions\UnknownUrl;
use Cabinet\Folder;
use Cabinet\Kind;
use Cabinet\Models\Entry;
use Cabinet\Sources\YouTube;
use Cabinet\Tests\Fixtures\ContactFolder;
use Cabinet\Tests\Fixtures\Contract;
use Cabinet\Tests\Fixtures\SharedFolder;
use Cabinet\Tests\Fixtures\Variant;
use Cabinet\Tests\TestCase;
use Illuminate\Http\Client\ConnectionException;
use Illuminate\Support\Facades\DB;
use Illuminate\Support\Facades\Http;
use Illuminate\Support\Facades\Storage;
use PHPUnit\Framework\Attributes\Test;

final class EntriesTest extends TestCase
{
    #[Test]
    public function files_are_stored_with_their_type_size_and_checksum(): void
    {
        $entry = $this->acme()->files(ContactFolder::Documents)->addBytes('offer.pdf', self::PDF);
        $this->assertSame(Kind::Pdf, $entry->kind);
        $this->assertSame('disk', $entry->source);
        $this->assertSame('application/pdf', $entry->mime);
        $this->assertSame(strlen(self::PDF), $entry->size);
        $this->assertSame(hash('sha256', self::PDF), $entry->checksum);
        $this->assertSame("cabinet/{$entry->id}/original.pdf", $entry->path);
        $this->assertSame('local', $entry->disk);
        $this->assertMatchesRegularExpression('/^[0-9a-z]{26}$/', $entry->id);
        Storage::disk('local')->assertExists($entry->path);
    }

    #[Test]
    public function rows_have_integer_times_and_json_without_escapes(): void
    {
        $entry = Folder::at('inbox/ü')->addUrl('https://example.com/a/b');
        $row = DB::table('cabinet_entries')->where('id', $entry->id)->first();
        $this->assertIsInt($row->created_at);
        $this->assertEqualsWithDelta(time(), $row->created_at, 5);
        $this->assertStringContainsString('"url":"https://example.com/a/b"', $row->metadata);
        $this->assertStringContainsString('"title":"example.com/a/b"', $row->metadata);
        $this->assertNull($row->variants);
        $folder = DB::table('cabinet_folders')->where('path', 'inbox/ü')->first();
        $this->assertSame('inbox', $folder->parent);
        $this->assertIsInt($folder->updated_at);
        $empty = Folder::at('inbox')->addBytes('a.txt', 'a');
        $this->assertSame('{}', DB::table('cabinet_entries')->where('id', $empty->id)->value('metadata'));
    }

    #[Test]
    public function images_record_their_size(): void
    {
        $entry = $this->acme()->files(ContactFolder::Images)->addBytes('photo.png', self::png(32, 16));
        $this->assertSame(['width' => 32, 'height' => 16], $entry->metadata);
    }

    #[Test]
    public function folders_refuse_what_their_rules_do_not_accept(): void
    {
        $this->assertThrows(fn () => $this->acme()->files(ContactFolder::Images)->addBytes('offer.pdf', self::PDF), Rejected::class);
        $this->assertThrows(
            fn () => $this->acme()->files(ContactFolder::Documents)->addBytes('big.txt', str_repeat('a', 2 * 1024 * 1024)),
            Rejected::class,
            'this folder accepts files of up to 1.0 MB, and this file has 2.0 MB',
        );
        $this->assertSame(0, Entry::query()->count());
        $this->assertSame([], Storage::disk('local')->allFiles());
    }

    #[Test]
    public function a_single_folder_keeps_the_newest_entry(): void
    {
        $avatar = $this->acme()->files(ContactFolder::Avatar);
        $first = $avatar->addBytes('one.png', self::png(4, 4));
        $second = $avatar->add(Contents::bytes('two.png', self::png(4, 4)));
        $this->assertSame([$first->id], $second->replaced);
        $this->assertCount(1, $avatar->entries());
        Storage::disk('local')->assertMissing($first->path);
    }

    #[Test]
    public function entries_rename_move_and_reorder(): void
    {
        $documents = $this->acme()->files(ContactFolder::Documents);
        $a = $documents->addBytes('a.txt', 'a');
        $b = $documents->addBytes('b.txt', 'b');
        $this->assertSame([0, 1], [$a->position, $b->position]);

        $a->rename('Alpha.txt');
        $this->assertThrows(fn () => $a->rename('x/y'), \Cabinet\Exceptions\InvalidPath::class);
        $a->reposition(5);
        $this->assertSame(['b.txt', 'Alpha.txt'], $documents->entries()->pluck('name')->all());
        $this->assertSame([0, 1], $documents->entries()->pluck('position')->all());

        $this->assertThrows(fn () => $b->moveTo($this->acme()->files(ContactFolder::Images)), Rejected::class);
        $b->moveTo(Folder::root());
        $this->assertSame('', $this->fresh($b)->folder);
        $this->assertSame(0, $this->fresh($b)->position);
    }

    #[Test]
    public function an_entry_owns_its_bytes(): void
    {
        $entry = $this->acme()->files(ContactFolder::Documents)->addBytes('a.pdf', self::PDF);
        $duplicate = $entry->duplicateTo($this->globex()->files(ContactFolder::Documents));
        $this->assertNotSame($entry->path, $duplicate->path);

        $entry->delete();
        Storage::disk('local')->assertMissing($entry->path);
        Storage::disk('local')->assertMissing("cabinet/{$entry->id}");
        Storage::disk('local')->assertExists($duplicate->path);
    }

    #[Test]
    public function youtube_links_become_videos_with_a_title(): void
    {
        Http::fake(['www.youtube.com/oembed*' => Http::response([
            'title' => 'Never Gonna Give You Up',
            'author_name' => 'Rick Astley',
            'thumbnail_url' => 'https://i.ytimg.com/vi/dQw4w9WgXcQ/hqdefault.jpg',
        ])]);
        $entry = $this->acme()->files(ContactFolder::Videos)->addUrl('https://youtu.be/dQw4w9WgXcQ');
        Http::assertSentCount(1);
        $this->assertSame(Kind::Video, $entry->kind);
        $this->assertSame('youtube', $entry->source);
        $this->assertSame('dQw4w9WgXcQ', $entry->external_id);
        $this->assertSame('Never Gonna Give You Up', $entry->name);
        $this->assertSame('Rick Astley', $entry->info()->author);
        $this->assertSame(['type' => 'embed', 'url' => 'https://www.youtube-nocookie.com/embed/dQw4w9WgXcQ', 'aspect' => 16 / 9], $entry->preview()->toArray());
        $this->assertStringContainsString('i.ytimg.com', $entry->url(Variant::Thumb));
    }

    #[Test]
    public function a_video_is_still_added_when_youtube_does_not_answer(): void
    {
        Http::fake(fn () => throw new ConnectionException('offline'));
        $entry = $this->acme()->files(ContactFolder::Videos)->addExternal(YouTube::NAME, 'dQw4w9WgXcQ');
        $this->assertSame('dQw4w9WgXcQ', $entry->name);
        $this->assertSame('https://i.ytimg.com/vi/dQw4w9WgXcQ/hqdefault.jpg', $entry->info()->thumbnail);
    }

    #[Test]
    public function sources_and_ids_are_checked(): void
    {
        Http::fake();
        $videos = $this->acme()->files(ContactFolder::Videos);
        $this->assertThrows(fn () => $videos->addExternal('youtube', 'nope'), Rejected::class, "`nope` isn't an ID of youtube");
        $this->assertThrows(fn () => $videos->addUrl('https://example.com'), Rejected::class, 'this folder accepts video, not link');
        $this->assertThrows(fn () => Folder::root()->addUrl('javascript:alert(1)'), UnknownUrl::class, 'no source recognizes `javascript:alert(1)`');
    }

    #[Test]
    public function links_store_custom_scheme_ids_without_fetching(): void
    {
        Http::fake();
        $music = Folder::at('shared')->folder(SharedFolder::Music->value);
        $track = $music->addUrl('spotify:track:4uLU6hMCjMI75M1A2tKUQC');
        $page = $music->addUrl('https://example.com/playlist');
        Http::assertNothingSent();
        $this->assertSame(Kind::Audio, $track->kind);
        $this->assertSame('link', $track->source);
        $this->assertSame('4uLU6hMCjMI75M1A2tKUQC', $track->name);
        $this->assertSame('https://open.spotify.com/embed/track/4uLU6hMCjMI75M1A2tKUQC', $track->preview()->url());
        $this->assertSame(Kind::Link, $page->kind);
        $this->assertSame("example.com\u{2215}playlist", $page->name);
    }

    #[Test]
    public function models_can_be_placed_in_folders(): void
    {
        $contract = Contract::query()->create(['id' => 7]);
        $entry = $this->acme()->folder()->addRecord($contract);
        $this->assertSame(Kind::Record, $entry->kind);
        $this->assertSame('record', $entry->source);
        $this->assertSame(['contract', '7'], [$entry->record_type, $entry->record_key]);
        $this->assertSame('Contract #7', $entry->name);
        $this->assertSame('/contracts/7', $entry->originalUrl());
        $this->assertSame(['type' => 'link', 'url' => '/contracts/7'], $entry->preview()->toArray());
    }

    #[Test]
    public function the_first_entry_of_a_folder_and_its_variant_url(): void
    {
        $avatar = $this->acme()->files(ContactFolder::Avatar);
        $this->assertNull($avatar->firstUrl(Variant::Thumb));
        $entry = $avatar->addBytes('me.png', self::png(16, 16));
        $this->assertSame("/cabinet/entries/{$entry->id}/variants/thumb", $avatar->firstUrl(Variant::Thumb));
        $this->assertSame($entry->id, $avatar->first()->id);
    }

    #[Test]
    public function entry_data_has_the_json_of_the_specification(): void
    {
        $entry = $this->acme()->files(ContactFolder::Images)->addBytes('photo.png', self::png(8, 8));
        $data = $entry->data();
        $this->assertSame([
            'id', 'folder', 'name', 'kind', 'source', 'size', 'mime', 'url', 'download_url', 'variants',
            'preview', 'info', 'position', 'created_at', 'sync', 'extra',
        ], array_keys($data));
        $this->assertSame("/cabinet/entries/{$entry->id}/content", $data['url']);
        $this->assertSame("/cabinet/entries/{$entry->id}/download", $data['download_url']);
        $this->assertSame(['card', 'thumb', 'wide'], array_keys($data['variants']));
        $this->assertSame(['type' => 'image', 'url' => "/cabinet/entries/{$entry->id}/content"], $data['preview']);
        $this->assertMatchesRegularExpression('/^\d{4}-\d\d-\d\dT\d\d:\d\d:\d\dZ$/', $data['created_at']);
        $this->assertNull($data['sync']);
        $this->assertEquals(new \stdClass, $data['extra']);
        $this->assertSame('{}', json_encode(Folder::at('x')->addBytes('a.txt', 'a')->data()['variants']));
    }
}
