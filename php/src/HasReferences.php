<?php

namespace Cabinet;

/**
 * A model that uses entries in roles. Declare the roles in a `References` enum, give it as the
 * constant `REFERENCES`, and use the trait {@see InteractsWithReferences}. The model type in the
 * database is the morph alias of the model, so it needs one.
 */
interface HasReferences
{
    /** The entries of the model in `role`. A string role has no rules: it is a list that detaches. */
    public function references(References|string $role): Role;

    /** The title of the model, for the browser and for error messages. */
    public function referenceTitle(): ?string;

    /** The page of the model, for the browser. */
    public function referenceUrl(): ?string;
}
