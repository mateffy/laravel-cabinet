<?php

namespace Cabinet;

/**
 * A model with a folder of its own, at `BASE/{key}`. Its fixed folders are inside it. Declare
 * the constants `BASE` (such as `contacts`) and `FOLDERS` (the `Folders` enum, optional), use
 * the trait {@see InteractsWithFolder}, and register the model with `Cabinet::model()`.
 *
 * ```php
 * class Contact extends Model implements HasFolder
 * {
 *     use InteractsWithFolder;
 *
 *     public const BASE = 'contacts';
 *     public const FOLDERS = ContactFolder::class;
 * }
 * ```
 */
interface HasFolder
{
    /** The name of this model's folder in `BASE`, usually its key. */
    public function folderKey(): string;

    /** The name that the browser shows for this model's folder. */
    public function folderLabel(): string;

    /** The model whose folder is `key`, to label it in the browser. */
    public static function findForFolder(string $key): ?self;

    /**
     * The models whose folders the browser lists in `BASE`. By default none.
     *
     * @return iterable<self>
     */
    public static function listForFolder(): iterable;

    /** This model's folder, such as `contacts/42`. */
    public function folder(): Folder;

    /** One of this model's fixed folders, such as `contacts/42/photos`. */
    public function files(Folders|string $folder): Folder;
}
