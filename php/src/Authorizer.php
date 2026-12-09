<?php

namespace Cabinet;

use Illuminate\Contracts\Auth\Authenticatable;

/**
 * Decides which requests the HTTP API serves. Most apps give a closure to `Cabinet::authorize()`.
 */
interface Authorizer
{
    public function authorize(?Authenticatable $user, Action $action, Target $target): bool;
}
