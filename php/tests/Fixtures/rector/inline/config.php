<?php

declare(strict_types=1);

use Cabinet\Rector\CabinetSetList;
use Rector\Config\RectorConfig;

/** The same set as the package: the test proves the set list and the rules in one process. */
return RectorConfig::configure()->withSets([CabinetSetList::UPGRADE_2_0])->withImportNames();
