<?php

namespace Cabinet\Connectors;

/**
 * A connector whose `list()` navigates by remote folder ID, such as Graph and Drive. Cabinet keeps
 * the folder ID of each path in the cache, and walks down from the mount root when the cache lost
 * it. A connector that navigates by path, such as Dropbox and the file systems, does not implement
 * this.
 */
interface UsesFolderIds {}
