<?php

namespace Cabinet\Actions;

use Cabinet\Models\Entry;
use JsonSerializable;

/** What a server action gives back to the browser. */
final class ActionResult implements JsonSerializable
{
    /** @var list<Entry> */
    private array $entries = [];

    private ?string $message = null;

    private bool $refresh = false;

    private ?string $downloadUrl = null;

    private ?string $redirectUrl = null;

    public static function make(): self
    {
        return new self;
    }

    /** A message for a toast. */
    public function message(?string $message): self
    {
        $this->message = $message;

        return $this;
    }

    /** The browser lists the folder again. */
    public function refresh(bool $refresh = true): self
    {
        $this->refresh = $refresh;

        return $this;
    }

    /** The browser downloads this URL. */
    public function download(?string $url): self
    {
        $this->downloadUrl = $url;

        return $this;
    }

    /** The browser opens this URL. */
    public function redirect(?string $url): self
    {
        $this->redirectUrl = $url;

        return $this;
    }

    /** @param  iterable<Entry>  $entries  Entries that the action made or changed. */
    public function entries(iterable $entries): self
    {
        foreach ($entries as $entry) {
            $this->entries[] = $entry;
        }

        return $this;
    }

    public function toArray(): array
    {
        return [
            'message' => $this->message,
            'refresh' => $this->refresh,
            'download_url' => $this->downloadUrl,
            'redirect_url' => $this->redirectUrl,
            'entries' => array_map(fn (Entry $entry) => $entry->data(), $this->entries),
        ];
    }

    public function jsonSerialize(): array
    {
        return $this->toArray();
    }
}
