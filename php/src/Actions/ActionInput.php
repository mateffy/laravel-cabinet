<?php

namespace Cabinet\Actions;

/** A field that the browser asks for before a server action runs. */
final class ActionInput
{
    /** @param  list<array{value: string, label: string}>|null  $options */
    private function __construct(
        public readonly string $name,
        public readonly string $label,
        public readonly string $type,
        public readonly ?array $options = null,
    ) {}

    public static function text(string $name, string $label): self
    {
        return new self($name, $label, 'text');
    }

    public static function textarea(string $name, string $label): self
    {
        return new self($name, $label, 'textarea');
    }

    /** A folder picker. The value is a folder path. */
    public static function folder(string $name, string $label): self
    {
        return new self($name, $label, 'folder');
    }

    /** @param  array<string, string>  $options  Labels by value. */
    public static function select(string $name, string $label, array $options): self
    {
        $choices = [];
        foreach ($options as $value => $text) {
            $choices[] = ['value' => (string) $value, 'label' => $text];
        }

        return new self($name, $label, 'select', $choices);
    }

    public function toArray(): array
    {
        $input = ['name' => $this->name, 'label' => $this->label, 'type' => $this->type];
        if ($this->options !== null) {
            $input['options'] = $this->options;
        }

        return $input;
    }
}
