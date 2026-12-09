<?php

namespace Cabinet;

use Cabinet\Exceptions\InvalidPath;
use JsonSerializable;
use Stringable;

/**
 * The path of a folder, such as `contacts/42/images`. The root is the empty path.
 *
 * As the Rust reference `FolderPath` in `src/path.rs`. Paths compare by bytes.
 */
final class FolderPath implements JsonSerializable, Stringable
{
    /** The longest folder path, in bytes. */
    public const MAX_PATH = 512;

    /** The longest name of a folder or an entry, in bytes. */
    public const MAX_NAME = 255;

    private function __construct(private readonly string $path) {}

    public static function root(): self
    {
        return new self('');
    }

    /** Why a path with a segment that starts with `@` cannot take new folders or entries. */
    public const RESERVED = 'a segment that starts with `@` is reserved';

    /** Parses a path. Leading and trailing slashes are removed; anything else that is not allowed is an error. */
    public static function parse(string $path): self
    {
        $trimmed = trim($path, '/');
        if ($trimmed === '') {
            return self::root();
        }
        if (strlen($trimmed) > self::MAX_PATH) {
            throw new InvalidPath($path, 'it is longer than 512 bytes');
        }
        foreach (explode('/', $trimmed) as $segment) {
            $problem = self::segmentProblem($segment);
            if ($problem !== null) {
                throw new InvalidPath($path, $problem);
            }
        }

        return new self($trimmed);
    }

    public static function from(self|string $path): self
    {
        return $path instanceof self ? $path : self::parse($path);
    }

    /**
     * The path of the folder `segment` inside this one. Slashes and characters that are not
     * allowed become `_`, so this never fails.
     */
    public function child(string|int $segment): self
    {
        $segment = self::sanitize((string) $segment);

        return new self($this->path === '' ? $segment : "{$this->path}/{$segment}");
    }

    /** The path of `relative` inside this folder. `relative` may have several segments. */
    public function join(string $relative): self
    {
        $relative = self::parse($relative);
        if ($relative->isRoot()) {
            return $this;
        }
        if ($this->isRoot()) {
            return $relative;
        }

        return self::parse("{$this->path}/{$relative->path}");
    }

    /** The folder that holds this one. The root has none. */
    public function parent(): ?self
    {
        if ($this->isRoot()) {
            return null;
        }
        $slash = strrpos($this->path, '/');

        return new self($slash === false ? '' : substr($this->path, 0, $slash));
    }

    /** The last segment, or `""` for the root. */
    public function name(): string
    {
        $slash = strrpos($this->path, '/');

        return $slash === false ? $this->path : substr($this->path, $slash + 1);
    }

    public function isRoot(): bool
    {
        return $this->path === '';
    }

    public function value(): string
    {
        return $this->path;
    }

    /** @return list<string> */
    public function segments(): array
    {
        return $this->path === '' ? [] : explode('/', $this->path);
    }

    /** Whether this folder is `ancestor` or lies inside it. */
    public function isWithin(self $ancestor): bool
    {
        return $ancestor->isRoot() || $this->path === $ancestor->path || str_starts_with($this->path, "{$ancestor->path}/");
    }

    /** Whether a segment starts with `@`. Such segments are reserved for feeds. */
    public function isReserved(): bool
    {
        foreach ($this->segments() as $segment) {
            if (str_starts_with($segment, '@')) {
                return true;
            }
        }

        return false;
    }

    /** This path, or an error when it is reserved: users and code cannot add folders or entries there. */
    public function writable(): self
    {
        if ($this->isReserved()) {
            throw new InvalidPath($this->path, self::RESERVED);
        }

        return $this;
    }

    public function equals(self|string $other): bool
    {
        return $this->path === ($other instanceof self ? $other->path : $other);
    }

    /**
     * This folder and every folder above it, up to the root, which is left out.
     *
     * @return list<self>
     */
    public function ancestors(): array
    {
        $paths = [];
        $current = $this;
        while (! $current->isRoot()) {
            $paths[] = $current;
            $current = $current->parent();
        }

        return $paths;
    }

    /** This path with `from` at its start replaced by `to`. */
    public function rebase(self $from, self $to): self
    {
        if ($this->path === $from->path) {
            return $to;
        }
        $rest = $from->isRoot() ? $this->path : substr($this->path, strlen($from->path) + 1);

        return $to->join($rest);
    }

    /** Why `segment` cannot be a folder or entry name, if it cannot. As the Rust reference `segment_problem`. */
    public static function segmentProblem(string $segment): ?string
    {
        return match (true) {
            $segment === '' => 'it has an empty segment',
            $segment === '.' || $segment === '..' => 'it has a `.` or `..` segment',
            strlen($segment) > self::MAX_NAME => 'a segment is longer than 255 bytes',
            self::hasControlOrBackslash($segment) => 'it has a control character or a backslash',
            self::trimUnicode($segment) !== $segment => 'a segment starts or ends with a space',
            default => null,
        };
    }

    /** Checks the name of an entry: one segment, without slashes. Returns the trimmed name. */
    public static function checkName(string $name): string
    {
        $name = self::trimUnicode($name);
        if (str_contains($name, '/')) {
            throw new InvalidPath($name, "a name can't contain `/`");
        }
        $problem = self::segmentProblem($name);
        if ($problem !== null) {
            throw new InvalidPath($name, $problem);
        }

        return $name;
    }

    /** Checks the name of a new folder: a name that does not start with `@`. */
    public static function checkFolderName(string $name): string
    {
        $name = self::checkName($name);
        if (str_starts_with($name, '@')) {
            throw new InvalidPath($name, self::RESERVED);
        }

        return $name;
    }

    private static function sanitize(string $segment): string
    {
        $cleaned = preg_replace('/[\/\\\\\p{Cc}]/u', '_', self::trimUnicode($segment)) ?? '_';

        return match (true) {
            $cleaned === '' => '_',
            $cleaned === '.' || $cleaned === '..' => str_replace('.', '_', $cleaned),
            strlen($cleaned) > self::MAX_NAME => mb_strcut($cleaned, 0, self::MAX_NAME, 'UTF-8'),
            default => $cleaned,
        };
    }

    private static function hasControlOrBackslash(string $segment): bool
    {
        return str_contains($segment, '\\') || preg_match('/\p{Cc}/u', $segment) === 1 || ! mb_check_encoding($segment, 'UTF-8');
    }

    /** Trims Unicode white space, as Rust's `str::trim`. */
    public static function trimUnicode(string $text): string
    {
        return preg_replace('/^[\p{White_Space}]+|[\p{White_Space}]+$/u', '', $text) ?? $text;
    }

    public function __toString(): string
    {
        return $this->path;
    }

    public function jsonSerialize(): string
    {
        return $this->path;
    }
}
