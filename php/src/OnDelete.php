<?php

namespace Cabinet;

/** What happens to a reference when its entry is deleted. */
enum OnDelete: string
{
    /** Deleting the entry removes the reference. */
    case Detach = 'detach';
    /** Deleting the entry is refused. */
    case Restrict = 'restrict';
}
