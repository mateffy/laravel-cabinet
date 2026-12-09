<?php

namespace Cabinet\Tests\Fixtures;

use Cabinet\Attributes\Folder;
use Cabinet\Folders;
use Cabinet\Kind;

enum SharedFolder: string implements Folders
{
    case Templates = 'templates';

    #[Folder(accepts: [Kind::Audio, Kind::Link])]
    case Music = 'music';
}
