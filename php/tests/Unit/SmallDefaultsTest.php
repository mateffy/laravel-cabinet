<?php

namespace Cabinet\Tests\Unit;

use Cabinet\Exceptions\InvalidPath;
use Cabinet\FolderPath;
use Cabinet\InteractsWithFolder;
use Cabinet\Kind;
use Cabinet\Rules;
use Cabinet\Sources\Disk;
use Cabinet\Sources\Record;
use Cabinet\Sources\YouTube;
use Cabinet\Tests\Fixtures\Contact;
use Cabinet\Tests\Fixtures\ContactFolder;
use Cabinet\Tests\Fixtures\Listing;
use Cabinet\Tests\Fixtures\SharedFolder;
use Cabinet\Tests\TestCase;
use Illuminate\Database\Eloquent\Model;
use PHPUnit\Framework\Attributes\Test;

/** The small defaults of the folders, the rules and the built-in sources. */
final class SmallDefaultsTest extends TestCase
{
    #[Test]
    public function the_folder_of_a_model_is_its_base_with_its_key(): void
    {
        $contact = Contact::query()->create(['id' => 7, 'name' => 'Acme']);

        // `Contact` overrides the default label with the name; the base and the key are the default.
        $this->assertSame('Acme', $contact->folderLabel());
        $this->assertSame('7', $contact->folderKey());
        $this->assertSame('crm/contacts/7', (string) $contact->folder());
    }

    #[Test]
    public function a_model_that_lists_its_folders_returns_its_rows(): void
    {
        Contact::query()->create(['id' => 1, 'name' => 'Acme']);
        Contact::query()->create(['id' => 2, 'name' => 'Globex']);

        $this->assertSame(['1', '2'], Contact::listForFolder()->pluck('id')->map(fn ($id) => (string) $id)->all());
    }

    #[Test]
    public function a_folder_of_another_model_is_not_a_folder_of_this_one(): void
    {
        $contact = Contact::query()->create(['id' => 7, 'name' => 'Acme']);

        $this->expectException(\InvalidArgumentException::class);
        $this->expectExceptionMessage('is not a folder of');
        $contact->files(SharedFolder::Music);
    }

    #[Test]
    public function a_folder_can_be_given_by_its_name(): void
    {
        $contact = Contact::query()->create(['id' => 7, 'name' => 'Acme']);

        $this->assertSame('crm/contacts/7/documents', (string) $contact->files('documents'));
    }

    #[Test]
    public function joining_a_root_path_gives_the_path_back(): void
    {
        $path = FolderPath::parse('archive/2026');

        $this->assertSame($path, $path->join(''));
        $this->assertSame('archive/2026', $path->writable()->value());
    }

    #[Test]
    public function a_path_is_json_as_its_string(): void
    {
        $this->assertSame('archive/2026', json_decode((string) json_encode(FolderPath::parse('archive/2026')), true));
    }

    #[Test]
    public function a_writable_path_that_is_reserved_is_refused(): void
    {
        $this->expectException(InvalidPath::class);
        FolderPath::parse('@feeds')->writable();
    }

    #[Test]
    public function rules_allow_what_they_do_not_refuse(): void
    {
        $rules = Rules::make(accepts: [Kind::Image], maxMegabytes: 1);

        $this->assertTrue($rules->allows(Kind::Image, 'disk', 100));
        $this->assertFalse($rules->allows(Kind::Pdf, 'disk', 100));
        $this->assertFalse($rules->allows(Kind::Image, 'disk', 2 * 1048576));
        $this->assertSame($rules->toArray(), $rules->jsonSerialize());
    }

    #[Test]
    public function rules_name_a_source_class_by_its_name(): void
    {
        $rules = Rules::make(sources: [YouTube::class, 'disk']);
        $this->assertSame(['youtube', 'disk'], $rules->sources);

        $rules = Rules::make(sources: [Disk::NAME]);
        $this->assertSame(['disk'], $rules->sources);
    }

    #[Test]
    public function the_disk_source_is_other_and_previews_nothing(): void
    {
        $source = new Disk;

        $this->assertSame('disk', $source->name());
        $this->assertSame(Kind::Other, $source->kind('x'));
        $this->assertSame(['type' => 'none'], $source->preview('x', new \Cabinet\ExternalInfo)->toArray());
    }

    #[Test]
    public function the_record_source_has_no_ids_of_its_own_and_previews_its_url(): void
    {
        $source = new Record;

        $this->assertSame('record', $source->name());
        $this->assertSame(Kind::Record, $source->kind('x'));
        $this->assertFalse($source->isValidId('x'));
        $this->assertSame(['type' => 'link', 'url' => '/listings/1'], $source->preview('x', new \Cabinet\ExternalInfo(url: '/listings/1'))->toArray());
        $this->assertSame(['type' => 'none'], $source->preview('x', new \Cabinet\ExternalInfo)->toArray());
    }

    #[Test]
    public function the_base_source_accepts_short_ids_and_resolves_to_nothing(): void
    {
        $source = new class extends \Cabinet\Sources\BaseSource
        {
            public function name(): string
            {
                return 'base';
            }

            public function kind(string $id): Kind
            {
                return Kind::Other;
            }

            public function preview(string $id, \Cabinet\ExternalInfo $info): \Cabinet\Preview
            {
                return \Cabinet\Preview::none();
            }
        };

        $this->assertTrue($source->isValidId('a'));
        $this->assertFalse($source->isValidId(''));
        $this->assertFalse($source->isValidId(str_repeat('a', 513)));
        $this->assertSame('base', $source->name());
        $this->assertNull($source->parse('https://example.com'));
        $this->assertSame(
            ['title' => null, 'author' => null, 'thumbnail' => null, 'duration' => null, 'url' => null],
            $source->resolve('a')->toArray(),
        );
    }
}
