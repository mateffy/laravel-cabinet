<?php

namespace Cabinet\Tests\Unit;

use PHPUnit\Framework\Attributes\Test;
use Rector\Testing\PHPUnit\AbstractRectorTestCase;

/**
 * Runs the upgrade set in the test process, so the rules themselves are measured, not only the
 * files they write. The fixtures are split: before and after are in the same file, separated by a
 * line of five dashes.
 *
 * `RectorTest` keeps the other half: a real `vendor/bin/rector` process on the cabinet 1 fixtures
 * proves that `php/rector.php` loads in an app that points at it.
 */
final class RectorRulesTest extends AbstractRectorTestCase
{
    #[Test]
    public function the_facade_calls_move_to_the_model(): void
    {
        $this->doTestFile(__DIR__.'/../Fixtures/rector/inline/replace_facade.php.inc');
    }

    #[Test]
    public function facade_calls_that_cabinet_2_cannot_change_stay_as_they_are(): void
    {
        $this->doTestFile(__DIR__.'/../Fixtures/rector/inline/kept_calls.php.inc');
    }

    #[Test]
    public function the_file_reference_calls_are_renamed(): void
    {
        $this->doTestFile(__DIR__.'/../Fixtures/rector/inline/rename_calls.php.inc');
    }

    #[Test]
    public function the_renamed_classes_are_not_changed_again(): void
    {
        $this->doTestFile(__DIR__.'/../Fixtures/rector/inline/unchanged.php.inc');
    }

    public function provideConfigFilePath(): string
    {
        return __DIR__.'/../Fixtures/rector/inline/config.php';
    }
}
