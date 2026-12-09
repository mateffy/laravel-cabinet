<?php

namespace Cabinet\Transformers;

use Cabinet\Fit;
use Cabinet\Spec;

/**
 * Variants made by imgproxy, by URL. With a key and a salt, the URLs are signed. Stores nothing.
 * As the Rust reference `src/transform/imgproxy.rs`.
 */
final class Imgproxy implements Transformer
{
    private ?string $key = null;

    private ?string $salt = null;

    public function __construct(private readonly string $base) {}

    /** Signs the URLs with the `IMGPROXY_KEY` and `IMGPROXY_SALT` of imgproxy, both in hex. */
    public function signed(string $keyHex, string $saltHex): self
    {
        $key = @hex2bin($keyHex);
        $salt = @hex2bin($saltHex);
        if ($key === false || $salt === false) {
            throw new \InvalidArgumentException('the imgproxy key and salt must be hex');
        }
        $this->key = $key;
        $this->salt = $salt;

        return $this;
    }

    public function url(Original $original, Spec $spec): string
    {
        $fit = match ($spec->fit) {
            Fit::Contain => 'fit',
            Fit::Cover => 'fill',
            Fit::Fill => 'force',
        };
        $path = "/rs:{$fit}:".($spec->width ?? 0).':'.($spec->height ?? 0);
        if ($spec->quality !== null) {
            $path .= "/q:{$spec->quality}";
        }
        $path .= '/'.self::base64Url($original->url);
        if ($spec->format !== null) {
            $path .= '.'.str_replace('jpg', 'jpeg', $spec->format->extension());
        }

        return rtrim($this->base, '/').'/'.$this->sign($path).$path;
    }

    public function make(string $bytes, Spec $spec): ?Made
    {
        return null;
    }

    public function makesFiles(): bool
    {
        return false;
    }

    /** The signature of `path`, as imgproxy documents it, or `insecure` without a key. */
    public function sign(string $path): string
    {
        if ($this->key === null || $this->salt === null) {
            return 'insecure';
        }

        return self::base64Url(hash_hmac('sha256', $this->salt.$path, $this->key, true));
    }

    private static function base64Url(string $bytes): string
    {
        return rtrim(strtr(base64_encode($bytes), '+/', '-_'), '=');
    }
}
