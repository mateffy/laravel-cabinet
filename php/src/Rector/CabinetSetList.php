<?php

namespace Cabinet\Rector;

/**
 * The Rector sets of cabinet. Point `withSets()` at a constant here instead of at a file path, so
 * the path of the set stays inside the package.
 *
 * ```php
 * return RectorConfig::configure()->withSets([CabinetSetList::UPGRADE_2_0]);
 * ```
 */
final class CabinetSetList
{
    /** The mechanical changes from cabinet 1 to cabinet 2. As specification section 18. */
    public const UPGRADE_2_0 = __DIR__.'/sets/upgrade-2.0.php';
}
