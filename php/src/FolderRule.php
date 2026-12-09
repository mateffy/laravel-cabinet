<?php

namespace Cabinet;

/**
 * A custom check for the entries of one fixed folder and the user folders in it:
 * `#[Folder(validate: MyRule::class)]`. The container makes the rule.
 */
interface FolderRule
{
    /** Why the folder refuses `candidate`, or `null` when it accepts it. A refusal is a 422. */
    public function check(Candidate $candidate): ?string;
}
