<?php

use Illuminate\Database\Migrations\Migration;
use Illuminate\Database\Schema\Blueprint;
use Illuminate\Support\Facades\Schema;

return new class extends Migration
{
    public function up(): void
    {
        Schema::create('contacts', function (Blueprint $table) {
            $table->id();
            $table->string('name');
        });
        Schema::create('contracts', function (Blueprint $table) {
            $table->id();
        });
        Schema::create('listings', function (Blueprint $table) {
            $table->id();
            $table->string('title');
        });
    }
};
