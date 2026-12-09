<?php

namespace Cabinet\Tests\Fixtures;

use Cabinet\Candidate;
use Cabinet\FolderRule;

final class SignedPdfs implements FolderRule
{
    public function check(Candidate $candidate): ?string
    {
        return str_ends_with($candidate->name, '.signed.pdf') ? null : 'this folder accepts signed PDFs only';
    }
}
