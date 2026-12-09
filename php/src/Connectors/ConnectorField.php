<?php

namespace Cabinet\Connectors;

/**
 * One field of the connect form of a connector. The four keys are those of specification
 * section 13.2; the React package reads them.
 */
final class ConnectorField
{
    private function __construct(
        public readonly string $name,
        public readonly string $label,
        public readonly string $type,
        public readonly bool $required,
    ) {}

    public static function text(string $name, string $label, bool $required = false): self
    {
        return new self($name, $label, 'text', $required);
    }

    public static function password(string $name, string $label, bool $required = false): self
    {
        return new self($name, $label, 'password', $required);
    }

    public static function number(string $name, string $label, bool $required = false): self
    {
        return new self($name, $label, 'number', $required);
    }

    /** A URL. React and the Rust crate both use this type for the two URL fields. */
    public static function url(string $name, string $label, bool $required = false): self
    {
        return new self($name, $label, 'url', $required);
    }

    public static function textarea(string $name, string $label, bool $required = false): self
    {
        return new self($name, $label, 'textarea', $required);
    }

    /** @return array{name: string, label: string, type: string, required: bool} */
    public function toArray(): array
    {
        return [
            'name' => $this->name,
            'label' => $this->label,
            'type' => $this->type,
            'required' => $this->required,
        ];
    }
}
