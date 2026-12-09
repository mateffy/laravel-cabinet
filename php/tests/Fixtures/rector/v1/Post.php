<?php

namespace App\Models;

use Cabinet\Exceptions\FileNotFound;
use Cabinet\Exceptions\FileStillReferenced;
use Cabinet\Exceptions\FileTypeNotAccepted;
use Cabinet\Exceptions\InvalidFileData;
use Cabinet\Exceptions\WrongSource;
use Cabinet\Facades\Cabinet;
use Cabinet\HasFiles;
use Cabinet\InteractsWithFiles;
use Illuminate\Database\Eloquent\Model;

final class Post extends Model implements HasFiles
{
    use InteractsWithFiles;

    public function thumbnail()
    {
        return $this->fileRef('thumbnail');
    }

    public function gallery()
    {
        return $this->fileRefs('gallery');
    }

    public function attachThumbnail($file): void
    {
        Cabinet::attach($file, to: $this, as: 'thumbnail');
    }

    public function attachAvatar($file): void
    {
        Cabinet::attach($file, to: $this);
    }

    public function attachGallery(array $files): void
    {
        Cabinet::syncMany($this, 'gallery', $files);
    }

    public function syncThumbnail($file): void
    {
        Cabinet::syncOne($this, 'thumbnail', $file);
    }

    public function find(array $types): void
    {
        try {
            throw new FileNotFound('missing');
        } catch (FileNotFound|FileStillReferenced|FileTypeNotAccepted|InvalidFileData|WrongSource $error) {
        }
    }
}
