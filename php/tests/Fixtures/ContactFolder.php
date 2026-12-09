<?php

namespace Cabinet\Tests\Fixtures;

use Cabinet\Attributes\Folder;
use Cabinet\Folders;
use Cabinet\Kind;
use Cabinet\Sources\YouTube;

enum ContactFolder: string implements Folders
{
    #[Folder(accepts: [Kind::Image], variants: [Variant::Thumb, Variant::Card])]
    case Images = 'images';

    #[Folder(label: 'Contracts & letters', accepts: [Kind::Pdf, Kind::Document, Kind::Text], max_megabytes: 1)]
    case Documents = 'documents';

    #[Folder(accepts: [Kind::Video], sources: [YouTube::class])]
    case Videos = 'videos';

    #[Folder(accepts: [Kind::Image], single: true)]
    case Avatar = 'avatar';

    #[Folder(disk: 'private', validate: SignedPdfs::class)]
    case Signed = 'signed';
}
