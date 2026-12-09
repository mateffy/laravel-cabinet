<?php

namespace Cabinet\Tests\Unit;

use Cabinet\Exceptions\InvalidPath;
use Cabinet\FolderPath;
use PHPUnit\Framework\Attributes\DataProvider;
use PHPUnit\Framework\Attributes\Test;
use PHPUnit\Framework\TestCase;

final class FolderPathTest extends TestCase
{
    #[Test]
    public function it_parses_and_normalizes(): void
    {
        $this->assertSame('contacts/42', FolderPath::parse('/contacts/42/')->value());
        $this->assertTrue(FolderPath::parse('')->isRoot());
        $this->assertTrue(FolderPath::parse('///')->isRoot());
        $this->assertSame('Images/Ä', FolderPath::parse('Images/Ä')->value());
    }

    public static function invalidPaths(): array
    {
        return [
            'empty segment' => ['a//b', 'the path `a//b` is not valid: it has an empty segment'],
            'dot dot' => ['a/../b', 'the path `a/../b` is not valid: it has a `.` or `..` segment'],
            'dot' => ['./b', 'the path `./b` is not valid: it has a `.` or `..` segment'],
            'nul' => ["a/\0b", "the path `a/\0b` is not valid: it has a control character or a backslash"],
            'backslash' => ['a\\b', 'the path `a\\b` is not valid: it has a control character or a backslash'],
            'space' => ['a/ b', 'the path `a/ b` is not valid: a segment starts or ends with a space'],
            'too long' => [str_repeat('x', 600), 'the path `'.str_repeat('x', 600).'` is not valid: it is longer than 512 bytes'],
            'long segment' => [str_repeat('x', 256), 'the path `'.str_repeat('x', 256).'` is not valid: a segment is longer than 255 bytes'],
        ];
    }

    #[Test]
    #[DataProvider('invalidPaths')]
    public function it_refuses_invalid_paths_with_the_reason(string $path, string $message): void
    {
        $this->expectException(InvalidPath::class);
        $this->expectExceptionMessage($message);
        FolderPath::parse($path);
    }

    #[Test]
    public function children_never_fail(): void
    {
        $root = FolderPath::root();
        $this->assertSame('a_b', $root->child('a/b')->value());
        $this->assertSame('__', $root->child('..')->value());
        $this->assertSame('_', $root->child('')->value());
        $this->assertSame('42/images', $root->child(42)->child('images')->value());
    }

    #[Test]
    public function it_walks_up(): void
    {
        $path = FolderPath::parse('a/b/c');
        $this->assertSame('a/b', $path->parent()->value());
        $this->assertSame('c', $path->name());
        $this->assertSame(['a/b/c', 'a/b', 'a'], array_map(fn (FolderPath $path) => $path->value(), $path->ancestors()));
        $this->assertTrue($path->isWithin(FolderPath::parse('a')));
        $this->assertFalse(FolderPath::parse('ab')->isWithin(FolderPath::parse('a')));
        $this->assertNull(FolderPath::root()->parent());
    }

    #[Test]
    public function it_rebases(): void
    {
        $moved = FolderPath::parse('a/b/c')->rebase(FolderPath::parse('a/b'), FolderPath::parse('x'));
        $this->assertSame('x/c', $moved->value());
    }

    #[Test]
    public function segments_with_an_at_sign_are_reserved_for_feeds(): void
    {
        $feed = FolderPath::parse('connections/teams/@recent');
        $this->assertTrue($feed->isReserved());
        $this->expectExceptionMessage('the path `connections/teams/@recent` is not valid: a segment that starts with `@` is reserved');
        $feed->writable();
    }

    #[Test]
    public function names_are_one_segment(): void
    {
        $this->assertSame('Report.pdf', FolderPath::checkName('  Report.pdf '));
        $this->expectExceptionMessage("the path `x/y` is not valid: a name can't contain `/`");
        FolderPath::checkName('x/y');
    }

    #[Test]
    public function folder_names_cannot_start_with_an_at_sign(): void
    {
        $this->expectExceptionMessage('the path `@recent` is not valid: a segment that starts with `@` is reserved');
        FolderPath::checkFolderName('@recent');
    }
}
