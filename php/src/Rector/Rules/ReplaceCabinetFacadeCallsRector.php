<?php

namespace Cabinet\Rector\Rules;

use PhpParser\Node;
use PhpParser\Node\Arg;
use PhpParser\Node\Expr;
use PhpParser\Node\Expr\Array_;
use PhpParser\Node\Expr\ArrayItem;
use PhpParser\Node\Expr\ConstFetch;
use PhpParser\Node\Expr\FuncCall;
use PhpParser\Node\Expr\MethodCall;
use PhpParser\Node\Expr\StaticCall;
use PhpParser\Node\Name;
use PhpParser\Node\Scalar\String_;
use Rector\Rector\AbstractRector;

/**
 * The calls on the facade that cabinet 2 makes on the model:
 *
 * - `Cabinet::attach($file, to: $model, as: 'cover')` → `$model->references('cover')->attach($file)`;
 * - `Cabinet::syncMany($model, 'gallery', $files)` → `$model->references('gallery')->sync($files)`;
 * - `Cabinet::syncOne($model, 'cover', $file)` → `$model->references('cover')->sync(array_filter([$file]))`.
 *
 * A call without `to`, and a call that cabinet 2 could not keep, is left as it is.
 */
final class ReplaceCabinetFacadeCallsRector extends AbstractRector
{
    private const FACADE = 'Cabinet\Facades\Cabinet';

    /** @return array<class-string<Node>> */
    public function getNodeTypes(): array
    {
        return [StaticCall::class];
    }

    public function refactor(Node $node): ?Node
    {
        if (! $node instanceof StaticCall || $this->getName($node->class) !== self::FACADE) {
            return null;
        }
        $arguments = $node->getArgs();

        return match ($this->getName($node->name)) {
            'attach' => $this->attach($arguments),
            'syncOne' => $this->sync($arguments, 'file'),
            'syncMany' => $this->sync($arguments, 'files'),
            default => null,
        };
    }

    /** @param list<Arg> $arguments */
    private function attach(array $arguments): ?MethodCall
    {
        $file = $this->argument($arguments, 0, 'file');
        $to = $this->argument($arguments, 1, 'to');
        if ($file === null || $to === null) {
            return null;
        }
        // Cabinet 1 allowed no role. The upgrade command moves those references to `default` too.
        $as = $this->argument($arguments, 2, 'as');
        $role = $as === null || $this->isNull($as->value) ? new String_('default') : $as->value;

        return new MethodCall(
            new MethodCall($to->value, 'references', [new Arg($role)]),
            'attach',
            [new Arg($file->value)],
        );
    }

    /** @param list<Arg> $arguments */
    private function sync(array $arguments, string $filesName): ?MethodCall
    {
        $record = $this->argument($arguments, 0, 'record');
        $role = $this->argument($arguments, 1, 'relationship');
        $files = $this->argument($arguments, 2, $filesName);
        if ($record === null || $role === null || $files === null) {
            return null;
        }
        $value = $files->value;
        if ($filesName === 'file') {
            // `syncOne` took one file or none; `sync` takes a list.
            $value = $this->isNull($value)
                ? new Array_([])
                : new FuncCall(new Name('array_filter'), [new Arg(new Array_([new ArrayItem($value)]))]);
        }

        return new MethodCall(
            new MethodCall($record->value, 'references', [new Arg($role->value)]),
            'sync',
            [new Arg($value)],
        );
    }

    private function isNull(Expr $value): bool
    {
        return $value instanceof ConstFetch && strtolower($value->name->toString()) === 'null';
    }

    /**
     * The argument with this name, or the argument at this position when the call does not name
     * its arguments.
     *
     * @param  list<Arg>  $arguments
     */
    private function argument(array $arguments, int $position, string $name): ?Arg
    {
        foreach ($arguments as $argument) {
            if ($argument->name?->toString() === $name) {
                return $argument;
            }
        }
        $positional = array_values(array_filter($arguments, fn (Arg $argument) => $argument->name === null));

        return $positional[$position] ?? null;
    }
}
