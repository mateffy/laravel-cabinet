<?php

namespace Workbench\App;

use Cabinet\Attributes\Reference;
use Cabinet\Kind;
use Cabinet\OnDelete;
use Cabinet\References;

/** The roles of {@see Contact}: one `avatar`, a list of `attachments`, and a `locked` attachment. */
enum ContactReference: string implements References
{
    #[Reference(one: true, accepts: [Kind::Image])]
    case Avatar = 'avatar';

    #[Reference(accepts: [Kind::Image, Kind::Pdf, Kind::Document, Kind::Text], max: 5)]
    case Attachments = 'attachments';

    #[Reference(onDelete: OnDelete::Restrict)]
    case Locked = 'locked';
}
