<?php

namespace Cabinet\Http;

use Cabinet\Support\Json;
use Illuminate\Http\JsonResponse;

/** JSON responses as cabinet writes them. */
final class Respond
{
    public static function json(mixed $data, int $status = 200): JsonResponse
    {
        return new JsonResponse($data, $status, [], Json::FLAGS);
    }
}
