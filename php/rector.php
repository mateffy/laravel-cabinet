<?php

declare(strict_types=1);

use Cabinet\Rector\CabinetSetList;
use Rector\Config\RectorConfig;

/**
 * The Rector configuration for the upgrade from cabinet 1 to cabinet 2.
 *
 * ```bash
 * vendor/bin/rector process --config vendor/mateffy/laravel-cabinet/php/rector.php
 * ```
 *
 * Without a path, Rector processes the project in the current directory. The parts of the upgrade
 * that need judgment are in the skill `cabinet-upgrade` of the package.
 */
return RectorConfig::configure()
    ->withPaths([getcwd()])
    ->withSkip(['*/vendor/*', '*/node_modules/*', '*/storage/*', '*/bootstrap/cache/*'])
    ->withSets([CabinetSetList::UPGRADE_2_0])
    ->withImportNames();
