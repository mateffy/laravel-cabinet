<?php

namespace Cabinet;

/**
 * The roles of a model: a backed enum whose cases have a `#[Reference]` attribute. The value of
 * a case is the role's name in the database.
 *
 * ```php
 * enum ListingRef: string implements References
 * {
 *     #[Reference(one: true, accepts: [Kind::Image])]
 *     case Cover = 'cover';
 * }
 * ```
 */
interface References extends \BackedEnum {}
