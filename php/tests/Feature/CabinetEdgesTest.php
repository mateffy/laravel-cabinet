<?php

namespace Cabinet\Tests\Feature;

use Cabinet\Attributes\Folder;
use Cabinet\Cabinet;
use Cabinet\CabinetServiceProvider;
use Cabinet\Folders;
use Cabinet\Kind;
use Cabinet\Models\Connection;
use Cabinet\Spec;
use Cabinet\Tests\Fixtures\Contact;
use Cabinet\Tests\Fixtures\ContactFolder;
use Cabinet\Tests\TestCase;
use PHPUnit\Framework\Attributes\Test;

/** The registration paths of the registry and the boot check that the ordinary tests do not reach. */
final class CabinetEdgesTest extends TestCase
{
    /** The problems of a registry, as the boot check reports them. */
    private function problems(Cabinet $cabinet): array
    {
        return $cabinet->problems();
    }

    #[Test]
    public function a_variant_can_be_registered_by_name_with_a_spec(): void
    {
        $cabinet = (new Cabinet)->variant('thumb', Spec::cover(64, 64));

        $this->assertSame(['thumb'], array_keys($cabinet->variantSpecs()));
        $this->assertSame(64, $cabinet->spec('thumb')->width);
    }

    #[Test]
    public function a_variant_enum_that_is_not_backed_is_refused(): void
    {
        $this->expectException(\InvalidArgumentException::class);
        $this->expectExceptionMessage('is not a backed enum');
        (new Cabinet)->variants(\stdClass::class);
    }

    #[Test]
    public function the_fixed_folders_of_a_class_that_is_not_an_enum_are_refused(): void
    {
        $this->expectException(\InvalidArgumentException::class);
        $this->expectExceptionMessage('is not a backed enum');
        Cabinet::fixedFolders(\stdClass::class);
    }

    #[Test]
    public function the_registry_gives_back_its_mounts_and_models(): void
    {
        $cabinet = (new Cabinet)->model(Contact::class)->fixed(ContactFolder::class, 'shared');

        $this->assertSame([Contact::class], $cabinet->models());
        $this->assertCount(2, $cabinet->mounts());
        $this->assertSame('crm/contacts', $cabinet->mounts()[0]->base->value());
    }

    #[Test]
    public function a_model_with_folders_and_no_base_is_a_problem(): void
    {
        $cabinet = (new Cabinet)->model(NoBase::class);

        $this->assertSame(
            ['the model `'.NoBase::class.'` has folders, but no constant `BASE`'],
            $this->problems($cabinet),
        );
    }

    #[Test]
    public function a_connector_whose_name_is_empty_or_too_long_is_a_problem(): void
    {
        $cabinet = (new Cabinet)
            ->connector(new NamedConnector(''))
            ->connector(new NamedConnector(str_repeat('n', 40)));

        $problems = $this->problems($cabinet);
        $this->assertCount(2, $problems);
        $this->assertStringContainsString('a connector name is 1 to 32 characters', $problems[0]);
    }

    #[Test]
    public function a_fixed_folder_with_an_invalid_name_or_a_duplicate_is_a_problem(): void
    {
        $cabinet = (new Cabinet)
            ->variants(\Cabinet\Tests\Fixtures\Variant::class)
            ->fixed(BadFolders::class, 'shared');

        $problems = $this->problems($cabinet);
        $this->assertStringContainsString('the fixed folder `bad/name` in `shared` isn\'t a valid name', implode("\n", $problems));
        $this->assertStringContainsString('`shared` has two fixed folders named `twice`', implode("\n", $problems));
        $this->assertStringContainsString('the fixed folder `shared/validates` validates with `stdClass`, which does not implement', implode("\n", $problems));
    }

    #[Test]
    public function two_models_on_the_same_base_are_a_problem(): void
    {
        $cabinet = (new Cabinet)->model(Contact::class)->model(SecondContact::class);

        $this->assertContains('two model types share the folder `crm/contacts`', $this->problems($cabinet));
    }

}

/** A model with folders but no `BASE` constant. */
final class NoBase implements \Cabinet\HasFolder
{
    use \Cabinet\InteractsWithFolder;

    public const FOLDERS = ContactFolder::class;
}

/** A model that shares the base of {@see Contact}. */
final class SecondContact extends Contact
{
    public const BASE = 'crm/contacts';

    public const FOLDERS = ContactFolder::class;

    protected $table = 'contacts';
}

/** The folders of the problems test: an invalid name, a duplicate, and a check that is not a rule. */
enum BadFolders: string implements Folders
{
    #[Folder]
    case Bad = 'bad/name';

    #[Folder]
    case Twice = 'twice';

    #[Folder]
    case TwiceAgain = 'twice';

    #[Folder(validate: \stdClass::class)]
    case Validates = 'validates';
}

/** A connector with a name the registry can check. */
final class NamedConnector implements \Cabinet\Connectors\Connector
{
    public function __construct(private readonly string $name) {}

    public function name(): string
    {
        return $this->name;
    }

    public function capabilities(): array
    {
        return [];
    }

    public function list(Connection $connection, ?string $folder, ?string $cursor): \Cabinet\Connectors\RemotePage
    {
        return new \Cabinet\Connectors\RemotePage;
    }

    public function stat(Connection $connection, string $id): ?\Cabinet\Connectors\RemoteItem
    {
        return null;
    }

    public function read(Connection $connection, string $id)
    {
        return null;
    }
}
