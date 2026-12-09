<?php

namespace Workbench\App;

use Cabinet\Attributes\Folder;
use Cabinet\Folders;
use Cabinet\Kind;

/**
 * The folders of {@see Contact}: `images` accepts images up to 1 MiB and makes image variants;
 * `documents` takes PDFs, documents and text; `avatar` holds one image.
 */
enum ContactFolder: string implements Folders
{
    #[Folder(accepts: [Kind::Image], max_megabytes: 1, variants: [Variant::Thumb, Variant::Card])]
    case Images = 'images';

    #[Folder(accepts: [Kind::Pdf, Kind::Document, Kind::Text], max_megabytes: 1)]
    case Documents = 'documents';

    #[Folder(accepts: [Kind::Image], single: true, variants: [Variant::Thumb])]
    case Avatar = 'avatar';
}
