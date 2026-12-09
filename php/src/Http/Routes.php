<?php

namespace Cabinet\Http;

use Cabinet\Http\Controllers\ActionController;
use Cabinet\Http\Controllers\ConnectionController;
use Cabinet\Http\Controllers\ConnectorController;
use Cabinet\Http\Controllers\ContentController;
use Cabinet\Http\Controllers\DownloadController;
use Cabinet\Http\Controllers\DuplicateController;
use Cabinet\Http\Controllers\EntryController;
use Cabinet\Http\Controllers\FolderController;
use Cabinet\Http\Controllers\LinkController;
use Cabinet\Http\Controllers\RemoteController;
use Cabinet\Http\Controllers\ThumbnailController;
use Cabinet\Http\Controllers\VariantController;
use Illuminate\Support\Facades\Route;

/**
 * The routes of the HTTP API that the React components use, relative to `CABINET_PREFIX`.
 *
 * | Method and path | Action |
 * | --- | --- |
 * | `GET /folders?path=…&search=…&cursor=…` | View |
 * | `POST /folders` | Create |
 * | `PATCH /folders` | Update |
 * | `DELETE /folders` | Delete |
 * | `POST /entries` (multipart) | Create |
 * | `POST /links` | Create |
 * | `POST /remote-entries` | Create |
 * | `GET /entries/{id}` | View |
 * | `PATCH /entries/{id}` | Update |
 * | `DELETE /entries/{id}` | Delete |
 * | `POST /entries/{id}/duplicates` | View, and Create on the folder |
 * | `GET /entries/{id}/content` | View |
 * | `GET /entries/{id}/download` | View |
 * | `GET /entries/{id}/variants/{variant}` | View |
 * | `POST /actions/{action}` | Run |
 * | `GET /connectors` | View |
 * | `GET /connections` | Manage |
 * | `POST /connections` | Manage |
 * | `PATCH /connections/{id}` | Manage |
 * | `DELETE /connections/{id}` | Manage |
 * | `POST /connections/{id}/sync` | Manage |
 * | `GET /connections/{id}/thumbnails/{item}` | View |
 * | `GET /connections/connect/{connector}` | Manage |
 * | `GET /connections/callback/{connector}` | — |
 */
final class Routes
{
    public static function register(): void
    {
        Route::name('cabinet.')->group(function () {
            Route::get('/folders', [FolderController::class, 'show'])->name('folders.show');
            Route::post('/folders', [FolderController::class, 'store'])->name('folders.store');
            Route::patch('/folders', [FolderController::class, 'update'])->name('folders.update');
            Route::delete('/folders', [FolderController::class, 'destroy'])->name('folders.destroy');
            Route::post('/entries', [EntryController::class, 'store'])->name('entries.store');
            Route::post('/links', [LinkController::class, 'store'])->name('links.store');
            Route::post('/remote-entries', [RemoteController::class, 'store'])->name('remote-entries.store');
            Route::get('/entries/{id}', [EntryController::class, 'show'])->name('entries.show');
            Route::patch('/entries/{id}', [EntryController::class, 'update'])->name('entries.update');
            Route::delete('/entries/{id}', [EntryController::class, 'destroy'])->name('entries.destroy');
            Route::post('/entries/{id}/duplicates', [DuplicateController::class, 'store'])->name('duplicates.store');
            Route::get('/entries/{id}/content', [ContentController::class, 'show'])->name('contents.show');
            Route::get('/entries/{id}/download', [DownloadController::class, 'show'])->name('downloads.show');
            Route::get('/entries/{id}/variants/{variant}', [VariantController::class, 'show'])->name('variants.show');
            Route::post('/actions/{action}', [ActionController::class, 'store'])->name('actions.store');
            Route::get('/connectors', [ConnectorController::class, 'index'])->name('connectors.index');
            Route::get('/connections/connect/{connector}', [ConnectionController::class, 'connect'])->name('connections.connect');
            Route::get('/connections/callback/{connector}', [ConnectionController::class, 'callback'])->name('connections.callback');
            Route::get('/connections', [ConnectionController::class, 'index'])->name('connections.index');
            Route::post('/connections', [ConnectionController::class, 'store'])->name('connections.store');
            Route::patch('/connections/{id}', [ConnectionController::class, 'update'])->name('connections.update');
            Route::delete('/connections/{id}', [ConnectionController::class, 'destroy'])->name('connections.destroy');
            Route::post('/connections/{id}/sync', [ConnectionController::class, 'sync'])->name('connections.sync');
            Route::get('/connections/{id}/thumbnails/{item}', [ThumbnailController::class, 'show'])->name('connections.thumbnails.show');
        });
    }
}
