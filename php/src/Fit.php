<?php

namespace Cabinet;

/** How an image fits the box of a variant. */
enum Fit: string
{
    /** Fits inside the box, and keeps the aspect ratio. */
    case Contain = 'contain';
    /** Fills the box, and crops what is outside. */
    case Cover = 'cover';
    /** Stretches to the box. */
    case Fill = 'fill';
}
