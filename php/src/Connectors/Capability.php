<?php

namespace Cabinet\Connectors;

/** What an optional connector method needs, by the names of the specification (section 9.2). */
enum Capability: string
{
    case Thumbnails = 'thumbnails';
    case Changes = 'changes';
    case Feeds = 'feeds';
    case Search = 'search';
    case Oauth = 'oauth';
}
