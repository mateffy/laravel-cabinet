<?php

namespace App\Models;

final class Post
{
    public function thumbnail()
    {
        return $this->fileRef('thumbnail');
    }

    public function gallery()
    {
        return $this->fileRefs('gallery');
    }

    public function dynamic($name)
    {
        return $this->{$name}('thumbnail');
    }

    public function other()
    {
        return $this->otherRef('thumbnail');
    }
}

-----
<?php

namespace App\Models;

final class Post
{
    public function thumbnail()
    {
        return $this->references('thumbnail');
    }

    public function gallery()
    {
        return $this->references('gallery');
    }

    public function dynamic($name)
    {
        return $this->{$name}('thumbnail');
    }

    public function other()
    {
        return $this->otherRef('thumbnail');
    }
}
