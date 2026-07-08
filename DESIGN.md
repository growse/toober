# Toober Design

This is a simple, generic DSP / mixer design.

Conceptually, the model is similar to that of a mixer. There's a single input channel of audio. This is then wired up to the input of a selected DSP module (e.g EQ, compressor etc.), and then the output is wired to an output bus. The output bus's job takes an arbitrary number of inputs, and mixes those together to a number of output channels which are wired to hardware output channels.
