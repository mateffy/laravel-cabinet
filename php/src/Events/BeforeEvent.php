<?php

namespace Cabinet\Events;

use Cabinet\Exceptions\Rejected;

/**
 * An event before an action. A listener can stop the action with a message, which the HTTP API
 * answers with a 422. Listeners run in the request.
 */
abstract class BeforeEvent
{
    private ?string $rejection = null;

    /** Stops the action with `message`. */
    public function reject(string $message): void
    {
        $this->rejection = $message;
    }

    public function rejection(): ?string
    {
        return $this->rejection;
    }

    /**
     * Sends the event, and throws when a listener rejected the action.
     *
     * @template T of BeforeEvent
     *
     * @param  T  $event
     * @return T
     */
    public static function ask(self $event): self
    {
        event($event);
        if ($event->rejection !== null) {
            throw new Rejected($event->rejection);
        }

        return $event;
    }
}
