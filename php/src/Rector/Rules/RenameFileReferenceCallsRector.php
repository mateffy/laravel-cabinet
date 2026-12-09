<?php

namespace Cabinet\Rector\Rules;

use PhpParser\Node;
use PhpParser\Node\Expr\MethodCall;
use PhpParser\Node\Identifier;
use Rector\Rector\AbstractRector;

/**
 * `$model->fileRef('cover')` and `$model->fileRefs('gallery')` become
 * `$model->references('cover')` and `$model->references('gallery')`.
 *
 * Cabinet 1 took a string name for a relationship; cabinet 2 takes a role, and a string role that
 * the enum of the model does not declare is allowed (the hatch of specification section 10.2). So
 * the argument stays as it is.
 */
final class RenameFileReferenceCallsRector extends AbstractRector
{
    /** @return array<class-string<Node>> */
    public function getNodeTypes(): array
    {
        return [MethodCall::class];
    }

    public function refactor(Node $node): ?Node
    {
        if (! $node instanceof MethodCall || ! $node->name instanceof Identifier) {
            return null;
        }
        if (! in_array($node->name->name, ['fileRef', 'fileRefs'], true)) {
            return null;
        }
        $node->name = new Identifier('references');

        return $node;
    }
}
