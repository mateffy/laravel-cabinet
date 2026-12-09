<?php

namespace Cabinet\Tests\Feature;

use Cabinet\Cabinet;
use Cabinet\CabinetServiceProvider;
use Cabinet\Exceptions\Misconfigured;
use Cabinet\Tests\Fixtures\Contact;
use Cabinet\Tests\Fixtures\ContactFolder;
use Cabinet\Tests\TestCase;
use Illuminate\Support\Facades\DB;
use PHPUnit\Framework\Attributes\Test;

final class BootTest extends TestCase
{
    private function check(Cabinet $cabinet): string
    {
        try {
            (new CabinetServiceProvider($this->app))->check($cabinet);
        } catch (Misconfigured $error) {
            return $error->getMessage();
        }

        return '';
    }

    #[Test]
    public function the_test_app_boots(): void
    {
        $this->assertSame('', $this->check($this->app->make(Cabinet::class)));
    }

    #[Test]
    public function the_app_does_not_start_with_the_api_and_no_authorizer(): void
    {
        $message = $this->check(new Cabinet);
        $this->assertStringStartsWith("cabinet is misconfigured:\n- ", $message);
        $this->assertStringContainsString('the HTTP API is on, but no authorizer is registered: add `.authorize(...)` to the provider, or set CABINET_ROUTES=false', $message);
        config(['cabinet.routes' => false]);
        $this->assertSame('', $this->check(new Cabinet));
    }

    #[Test]
    public function the_app_does_not_start_with_variants_it_does_not_know(): void
    {
        $cabinet = (new Cabinet)->model(Contact::class)->authorize(fn () => true);
        $this->assertStringContainsString('uses the variant `thumb`, which isn\'t registered', $this->check($cabinet));
    }

    #[Test]
    public function the_app_does_not_start_with_a_table_prefix_or_a_newer_schema(): void
    {
        $cabinet = (new Cabinet)->authorize(fn () => true);
        config(['database.connections.testing.prefix' => 'app_']);
        $this->assertStringContainsString('has a table prefix', $this->check($cabinet));
        config(['database.connections.testing.prefix' => '']);

        DB::table('cabinet_meta')->where('key', 'schema_version')->update(['value' => '3']);
        $this->assertStringContainsString('the cabinet tables have the schema version 3', $this->check($cabinet));
    }

    #[Test]
    public function the_app_does_not_start_with_models_without_a_morph_alias(): void
    {
        \Illuminate\Database\Eloquent\Relations\Relation::requireMorphMap(false);
        \Illuminate\Database\Eloquent\Relations\Relation::$morphMap = [];
        $cabinet = (new Cabinet)->model(\Cabinet\Tests\Fixtures\Listing::class)->authorize(fn () => true);
        $this->assertStringContainsString('has references or records, but no morph alias', $this->check($cabinet));
    }

    #[Test]
    public function the_app_does_not_start_with_bad_folders_or_prefixes(): void
    {
        config(['cabinet.prefix' => 'cabinet/']);
        $cabinet = (new Cabinet)->fixed(ContactFolder::class, 'a//b')->fixed(ContactFolder::class, 'x')->authorize(fn () => true);
        $message = $this->check($cabinet);
        $this->assertStringContainsString('`a//b` isn\'t a valid folder path', $message);
        $this->assertStringContainsString('CABINET_PREFIX `cabinet/` must start with `/`', $message);
        $this->assertStringContainsString('the fixed folder `x/videos` accepts the source `youtube`, which isn\'t registered', $message);
    }
}
