<?php

declare(strict_types=1);

use Cabinet\Rector\Rules\RenameFileReferenceCallsRector;
use Cabinet\Rector\Rules\ReplaceCabinetFacadeCallsRector;
use Rector\Config\RectorConfig;
use Rector\Renaming\Rector\Name\RenameClassRector;

/**
 * The mechanical changes from cabinet 1 to cabinet 2: the renamed interfaces and traits, the
 * renamed exceptions, and the calls that moved from the facade to the model. The parts that need
 * judgment are in the agent skill `cabinet-upgrade`.
 */
return static function (RectorConfig $rectorConfig): void {
    $rectorConfig->ruleWithConfiguration(RenameClassRector::class, [
        'Cabinet\HasFiles' => 'Cabinet\HasReferences',
        'Cabinet\InteractsWithFiles' => 'Cabinet\InteractsWithReferences',
        'Cabinet\Exceptions\FileNotFound' => 'Cabinet\Exceptions\EntryNotFound',
        'Cabinet\Exceptions\FileStillReferenced' => 'Cabinet\Exceptions\EntryInUse',
        'Cabinet\Exceptions\FileTypeNotAccepted' => 'Cabinet\Exceptions\Rejected',
        'Cabinet\Exceptions\InvalidFileData' => 'Cabinet\Exceptions\Rejected',
        'Cabinet\Exceptions\WrongSource' => 'Cabinet\Exceptions\UnknownSource',
    ]);
    $rectorConfig->rule(RenameFileReferenceCallsRector::class);
    $rectorConfig->rule(ReplaceCabinetFacadeCallsRector::class);
};
