<?php

namespace Cabinet\Tests\Conformance;

use Cabinet\Attributes\Folder;
use Cabinet\Folders;
use Cabinet\Kind;

/** The fixed folders of the conformance fixture app. */
enum ContactFolders: string implements Folders
{
    /** Images, one entry at a time. */
    #[Folder(accepts: [Kind::Image], single: true)]
    case Photos = 'photos';

    /** Pdf, documents and text. */
    #[Folder(accepts: [Kind::Document, Kind::Pdf, Kind::Text])]
    case Documents = 'documents';
}
