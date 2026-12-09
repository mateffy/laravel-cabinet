<?php

namespace Cabinet\Tests\Feature;

use Cabinet\Action;
use Cabinet\Actions\ActionInput;
use Cabinet\Actions\ActionResult;
use Cabinet\Actions\ServerAction;
use Cabinet\Facades\Cabinet;
use Cabinet\Folder;
use Cabinet\Kind;
use Cabinet\Models\Entry;
use Cabinet\Target;
use Cabinet\Tests\TestCase;
use Illuminate\Database\Eloquent\Collection;
use Illuminate\Support\Facades\Http;
use PHPUnit\Framework\Attributes\Test;

final class ActionsTest extends TestCase
{
    #[Test]
    public function listings_show_the_actions_of_the_folder(): void
    {
        Cabinet::action(ServerAction::make('send-to-client', 'Send to client')
            ->icon('send')->kinds([Kind::Pdf])->many()->folders(['crm'])
            ->input([ActionInput::text('note', 'Note'), ActionInput::select('tone', 'Tone', ['warm' => 'Warm'])])
            ->handle(fn () => ActionResult::make()));
        $this->acme();

        $names = fn (string $path) => array_column($this->getJson("/cabinet/folders?path={$path}")->json('actions'), 'name');
        $this->assertSame(['download', 'rename', 'move', 'duplicate', 'delete', 'refresh', 'copy-to-cabinet', 'detach'], $names(''));
        $this->assertContains('send-to-client', $names('crm/contacts/1'));
        $this->getJson('/cabinet/folders?path=crm')->assertJsonPath('actions.8', [
            'name' => 'send-to-client', 'label' => 'Send to client', 'icon' => 'send', 'kinds' => ['pdf'], 'sources' => [],
            'many' => true, 'confirm' => null, 'danger' => false,
            'input' => [['name' => 'note', 'label' => 'Note', 'type' => 'text'], ['name' => 'tone', 'label' => 'Tone', 'type' => 'select', 'options' => [['value' => 'warm', 'label' => 'Warm']]]],
        ]);
        $this->getJson('/cabinet/folders?path=crm')->assertJsonPath('actions.5.sources', ['record', 'link', 'youtube', 'vimeo', 'graph', 'google', 'dropbox', 'sftp', 'ftp', 'webdav', 's3']);
    }

    #[Test]
    public function custom_actions_run_after_the_authorizer(): void
    {
        $runs = [];
        Cabinet::authorize(function ($user, Action $action, Target $target) use (&$runs) {
            if ($action === Action::Run) {
                $runs[] = [$target->action, $target->entry?->name];
            }

            return true;
        });
        Cabinet::action(ServerAction::make('stamp', 'Stamp')->many()->handle(
            fn (Collection $entries, array $input) => ActionResult::make()
                ->message("Stamped {$entries->count()} with {$input['mark']}")
                ->entries($entries)
        ));
        $a = Folder::at('inbox')->addBytes('a.txt', 'a');
        $b = Folder::at('inbox')->addBytes('b.txt', 'b');

        $this->postJson('/cabinet/actions/stamp', ['entries' => [$a->id, $b->id], 'input' => ['mark' => 'OK']])
            ->assertOk()
            ->assertJsonPath('message', 'Stamped 2 with OK')
            ->assertJsonPath('refresh', false)
            ->assertJsonPath('download_url', null)
            ->assertJsonPath('redirect_url', null)
            ->assertJsonPath('entries.1.name', 'b.txt');
        $this->assertSame([['stamp', 'a.txt'], ['stamp', 'b.txt']], $runs);
        $this->postJson('/cabinet/actions/nothing', ['entries' => [$a->id]])->assertNotFound()->assertExactJson(['message' => 'no action `nothing`']);
        $this->postJson('/cabinet/actions/stamp', ['entries' => []])->assertUnprocessable()->assertExactJson(['message' => 'choose at least one entry']);
    }

    #[Test]
    public function the_built_in_actions_work(): void
    {
        $a = Folder::at('inbox')->addBytes('a.txt', 'a');
        $b = Folder::at('inbox')->addBytes('b.txt', 'b');

        $this->postJson('/cabinet/actions/download', ['entries' => [$a->id]])->assertOk()->assertJsonPath('download_url', "/cabinet/entries/{$a->id}/download");
        $this->postJson('/cabinet/actions/download', ['entries' => [$a->id, $b->id]])->assertUnprocessable()
            ->assertExactJson(['message' => 'the action `download` works on one entry at a time']);
        $this->postJson('/cabinet/actions/rename', ['entries' => [$a->id], 'input' => ['name' => ' Alpha.txt ']])->assertOk()
            ->assertJsonPath('entries.0.name', 'Alpha.txt')->assertJsonPath('refresh', true);
        $this->postJson('/cabinet/actions/rename', ['entries' => [$a->id], 'input' => ['name' => '']])->assertUnprocessable()->assertExactJson(['message' => 'give a name']);
        $this->postJson('/cabinet/actions/move', ['entries' => [$a->id, $b->id], 'input' => ['folder' => 'archive']])->assertOk();
        $this->assertCount(2, Folder::at('archive')->entries());
        $this->postJson('/cabinet/actions/duplicate', ['entries' => [$a->id]])->assertOk()->assertJsonPath('entries.0.folder', 'archive');
        $this->assertCount(3, Folder::at('archive')->entries());
        $this->postJson('/cabinet/actions/delete', ['entries' => [$a->id, $b->id]])->assertOk()->assertJsonPath('refresh', true);
        $this->assertSame(1, Entry::query()->count());
    }

    #[Test]
    public function actions_refuse_entries_they_do_not_show_for(): void
    {
        Http::fake();
        $link = Folder::at('inbox')->addUrl('https://example.com');
        $this->postJson('/cabinet/actions/download', ['entries' => [$link->id]])->assertUnprocessable()
            ->assertExactJson(['message' => "the action `download` doesn't work on `example.com`"]);
        $this->postJson('/cabinet/actions/refresh', ['entries' => [$link->id]])->assertOk()->assertJsonPath('entries.0.info.title', 'example.com');
    }

    #[Test]
    public function apps_can_remove_and_replace_built_in_actions(): void
    {
        Cabinet::removeAction('delete');
        Cabinet::action(ServerAction::make('download', 'Get')->handle(fn () => ActionResult::make()->redirect('https://example.com')));
        $a = Folder::at('inbox')->addBytes('a.txt', 'a');
        $this->postJson('/cabinet/actions/delete', ['entries' => [$a->id]])->assertNotFound();
        $this->postJson('/cabinet/actions/download', ['entries' => [$a->id]])->assertOk()->assertJsonPath('redirect_url', 'https://example.com');
    }
}
