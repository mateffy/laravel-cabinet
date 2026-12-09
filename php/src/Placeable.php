<?php

namespace Cabinet;

/**
 * A model that can be placed in folders as a record, like a file: a contract next to its PDF.
 * The record type is the morph alias of the model, so it needs one. The entry stores the title
 * and the URL from when it was added; `cabinet:refresh` updates them.
 */
interface Placeable
{
    /** The key of the model. */
    public function recordKey(): string;

    /** The name that the entry shows. */
    public function recordTitle(): string;

    /** The page to open for the model. */
    public function recordUrl(): ?string;
}
