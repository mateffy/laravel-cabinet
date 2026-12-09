<?php

namespace App\Models;

use Cabinet\Facades\Cabinet;

final class Post
{
    public function attachWithRole($file): void
    {
        Cabinet::attach($file, to: $this, as: 'thumbnail');
    }

    public function attachNamed($file): void
    {
        Cabinet::attach(file: $file, to: $this, as: 'cover');
    }

    public function attachWithoutRole($file): void
    {
        Cabinet::attach($file, to: $this);
    }

    public function attachWithoutRoleByPosition($file): void
    {
        Cabinet::attach($file, $this, null);
    }

    public function syncGallery(array $files): void
    {
        Cabinet::syncMany($this, 'gallery', $files);
    }

    public function syncGalleryNamed(array $files): void
    {
        Cabinet::syncMany(record: $this, relationship: 'gallery', files: $files);
    }

    public function syncThumbnail($file): void
    {
        Cabinet::syncOne($this, 'thumbnail', $file);
    }

    public function syncNoThumbnail($file): void
    {
        Cabinet::syncOne($this, 'thumbnail', null);
    }
}
-----
<?php

namespace App\Models;

final class Post
{
    public function attachWithRole($file): void
    {
        $this->references('thumbnail')->attach($file);
    }

    public function attachNamed($file): void
    {
        $this->references('cover')->attach($file);
    }

    public function attachWithoutRole($file): void
    {
        $this->references('default')->attach($file);
    }

    public function attachWithoutRoleByPosition($file): void
    {
        $this->references('default')->attach($file);
    }

    public function syncGallery(array $files): void
    {
        $this->references('gallery')->sync($files);
    }

    public function syncGalleryNamed(array $files): void
    {
        $this->references('gallery')->sync($files);
    }

    public function syncThumbnail($file): void
    {
        $this->references('thumbnail')->sync(array_filter([$file]));
    }

    public function syncNoThumbnail($file): void
    {
        $this->references('thumbnail')->sync([]);
    }
}
