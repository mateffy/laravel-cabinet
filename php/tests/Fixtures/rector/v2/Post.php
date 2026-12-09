<?php

namespace App\Models;

use Cabinet\HasReferences;
use Cabinet\InteractsWithReferences;
use Cabinet\Exceptions\EntryNotFound;
use Cabinet\Exceptions\EntryInUse;
use Cabinet\Exceptions\Rejected;
use Cabinet\Exceptions\UnknownSource;
use Illuminate\Database\Eloquent\Model;

final class Post extends Model implements HasReferences
{
    use InteractsWithReferences;

    public function thumbnail()
    {
        return $this->references('thumbnail');
    }

    public function gallery()
    {
        return $this->references('gallery');
    }

    public function attachThumbnail($file): void
    {
        $this->references('thumbnail')->attach($file);
    }

    public function attachAvatar($file): void
    {
        $this->references('default')->attach($file);
    }

    public function attachGallery(array $files): void
    {
        $this->references('gallery')->sync($files);
    }

    public function syncThumbnail($file): void
    {
        $this->references('thumbnail')->sync(array_filter([$file]));
    }

    public function find(array $types): void
    {
        try {
            throw new EntryNotFound('missing');
        } catch (EntryNotFound|EntryInUse|Rejected|Rejected|UnknownSource $error) {
        }
    }
}
