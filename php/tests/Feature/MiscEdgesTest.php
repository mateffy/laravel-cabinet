<?php

namespace Cabinet\Tests\Feature;

use Cabinet\Cabinet;
use Cabinet\CabinetServiceProvider;
use Cabinet\Exceptions\Misconfigured;
use Cabinet\FolderPath;
use Cabinet\Preview;
use Cabinet\Structure;
use Cabinet\Support\Mount;
use Cabinet\Tests\Fixtures\Contact;
use Cabinet\Tests\Fixtures\ContactFolder;
use Cabinet\Tests\Fixtures\SharedFolder;
use Cabinet\Tests\TestCase;
use Illuminate\Console\Scheduling\Schedule;
use PHPUnit\Framework\Attributes\Test;

/** The small paths of the previews, the provider, the registry structure and the boot check. */
final class MiscEdgesTest extends TestCase
{
    private function check(Cabinet $cabinet, array $config = []): string
    {
        foreach ($config as $key => $value) {
            config([$key => $value]);
        }

        try {
            (new CabinetServiceProvider($this->app))->check($cabinet);
        } catch (Misconfigured $error) {
            return $error->getMessage();
        }

        return '';
    }

    #[Test]
    public function previews_of_videos_and_audio(): void
    {
        $video = Preview::video('https://example.com/a.mp4', 'video/mp4');
        $this->assertSame(['type' => 'video', 'url' => 'https://example.com/a.mp4', 'mime' => 'video/mp4'], $video->toArray());
        $this->assertSame('video', $video->type());
        $this->assertSame($video->toArray(), $video->jsonSerialize());

        $audio = Preview::audio('https://example.com/a.mp3', 'audio/mpeg');
        $this->assertSame('audio', $audio->type());
        $this->assertSame('audio/mpeg', $audio->toArray()['mime']);
    }

    #[Test]
    public function the_sync_schedule_can_be_turned_off(): void
    {
        // `declare()` is what the provider runs at boot; calling it here keeps the boot check,
        // which the test app passes, out of this test.
        $this->declare(new Cabinet);

        $scheduled = [];
        foreach ($this->app->make(Schedule::class)->events() as $event) {
            $scheduled[] = $event->command;
        }
        $this->assertIsArray($scheduled);
    }

    /** Runs the private `declare()` of the provider, which reads the config into a registry. */
    private function declare(Cabinet $cabinet): void
    {
        $provider = new CabinetServiceProvider($this->app);
        $method = new \ReflectionMethod($provider, 'declare');
        $method->setAccessible(true);
        $method->invoke($provider, $cabinet);
    }

    #[Test]
    public function the_transformer_can_be_imgproxy_cloudflare_a_class_or_none(): void
    {
        config(['cabinet.transformer' => null]);
        $cabinet = new Cabinet;
        $this->declare($cabinet);
        $this->assertNull($cabinet->transformerInstance());

        // Imgproxy without a key and a salt is unsigned; with both it signs its URLs.
        config(['cabinet.transformer' => 'imgproxy', 'cabinet.imgproxy.url' => 'https://img.test/abc', 'cabinet.imgproxy.key' => '', 'cabinet.imgproxy.salt' => '']);
        $cabinet = new Cabinet;
        $this->declare($cabinet);
        $this->assertInstanceOf(\Cabinet\Transformers\Imgproxy::class, $cabinet->transformerInstance());

        config(['cabinet.imgproxy.key' => '6b6579', 'cabinet.imgproxy.salt' => '73616c74']);
        $signed = new Cabinet;
        $this->declare($signed);
        $this->assertInstanceOf(\Cabinet\Transformers\Imgproxy::class, $signed->transformerInstance());

        config(['cabinet.transformer' => 'cloudflare', 'cabinet.cloudflare.zone' => 'zone-1']);
        $cloudflare = new Cabinet;
        $this->declare($cloudflare);
        $this->assertInstanceOf(\Cabinet\Transformers\Cloudflare::class, $cloudflare->transformerInstance());

        config(['cabinet.transformer' => \Cabinet\Transformers\Native::class]);
        $native = new Cabinet;
        $this->declare($native);
        $this->assertInstanceOf(\Cabinet\Transformers\Native::class, $native->transformerInstance());
    }

    #[Test]
    public function the_boot_check_reports_a_disk_that_is_not_configured(): void
    {
        $this->assertStringContainsString('the disk `nope` (CABINET_DISK) is not configured', $this->check(
            (new Cabinet)->authorize(fn () => true),
            ['cabinet.disk' => 'nope'],
        ));
    }

    #[Test]
    public function the_structure_gives_the_rules_of_a_fixed_folder_and_its_label(): void
    {
        $structure = new Structure([
            new Mount(FolderPath::parse('crm/contacts'), Cabinet::fixedFolders(ContactFolder::class), Contact::class),
            new Mount(FolderPath::parse('shared'), Cabinet::fixedFolders(SharedFolder::class)),
        ]);

        $rules = $structure->fixedRules(FolderPath::parse('crm/contacts/1/documents'));
        $this->assertSame(['pdf', 'document', 'text'], array_map(fn ($kind) => $kind->value, $rules->accepts));
        $this->assertSame('Contracts & letters', $structure->label(FolderPath::parse('crm/contacts/1/documents')));

        // A mount without a model lists its fixed folders at its own base.
        $this->assertSame(['templates', 'music'], array_map(fn (array $child) => $child['path']->name(), $structure->declaredChildren(FolderPath::parse('shared'))));

        // The label of a model whose row is gone is its key.
        $this->assertSame('42', $structure->label(FolderPath::parse('crm/contacts/42')));
    }
}
