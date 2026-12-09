<?php

namespace Cabinet\Exceptions;

use Cabinet\Support\Json;
use Illuminate\Http\JsonResponse;
use Illuminate\Http\Request;
use Symfony\Component\HttpKernel\Exception\HttpException;

/**
 * What can go wrong in cabinet. Each error has the HTTP status that the API answers with, and
 * renders as `{ "message": string }` for JSON requests.
 */
abstract class CabinetException extends HttpException
{
    public function __construct(string $message, int $status)
    {
        parent::__construct($status, $message);
    }

    public function render(Request $request): ?JsonResponse
    {
        if (! $request->expectsJson() && ! $request->routeIs('cabinet.*')) {
            return null;
        }

        return new JsonResponse(['message' => $this->getMessage()], $this->getStatusCode(), [], Json::FLAGS);
    }
}
