<?php

namespace Cabinet;

/**
 * The image variants of an app: a backed enum whose cases have a `#[Variant]` attribute. The
 * value of a case is the variant's name in URLs, in JSON and in the database.
 *
 * ```php
 * enum Variant: string implements Variants
 * {
 *     #[Variant(cover: [320, 320], format: Format::Webp)]
 *     case Thumb = 'thumb';
 * }
 * ```
 */
interface Variants extends \BackedEnum {}
