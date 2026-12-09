<?php

namespace Cabinet;

/**
 * The fixed folders of a model, or of a part of the app: a backed enum whose cases have a
 * `#[Folder]` attribute. The value of a case is the folder's name in paths.
 *
 * ```php
 * enum ContactFolder: string implements Folders
 * {
 *     #[Folder(accepts: [Kind::Image], single: true)]
 *     case Photos = 'photos';
 * }
 * ```
 */
interface Folders extends \BackedEnum {}
