<?php

namespace Cabinet\Tests\Unit;

use PHPUnit\Framework\Attributes\Test;
use PHPUnit\Framework\TestCase;
use Symfony\Component\Process\Process;

/**
 * Runs the Rector set of the package on the cabinet 1 fixtures and compares the result with the
 * cabinet 2 fixtures. A real Rector run also proves that the configuration of `php/rector.php`
 * loads in an app that points at it.
 */
final class RectorTest extends TestCase
{
    #[Test]
    public function the_upgrade_set_changes_the_cabinet_1_api(): void
    {
        $root = dirname(__DIR__, 3);
        $source = dirname(__DIR__, 2).'/tests/Fixtures/rector/v1';
        $expected = dirname(__DIR__, 2).'/tests/Fixtures/rector/v2';
        $work = sys_get_temp_dir().'/cabinet-rector-'.bin2hex(random_bytes(6));
        $this->assertTrue(mkdir($work));
        foreach (glob($source.'/*.php') ?: [] as $file) {
            copy($file, $work.'/'.basename($file));
        }

        try {
            $process = new Process([
                PHP_BINARY,
                $root.'/vendor/bin/rector',
                'process',
                $work,
                '--config', dirname(__DIR__, 2).'/rector.php',
                '--clear-cache',
                '--no-progress-bar',
                '--no-diffs',
            ], $root);
            $process->setTimeout(120);
            $process->run();
            $this->assertTrue($process->isSuccessful(), $process->getErrorOutput().$process->getOutput());
            foreach (glob($expected.'/*.php') ?: [] as $file) {
                $this->assertSame(
                    file_get_contents($file),
                    file_get_contents($work.'/'.basename($file)),
                    'Rector did not change '.basename($file).' as the set says.',
                );
            }
        } finally {
            foreach (glob($work.'/*') ?: [] as $file) {
                unlink($file);
            }
            rmdir($work);
        }
    }
}
