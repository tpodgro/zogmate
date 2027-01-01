#!/usr/bin/env python3
"""Range pour Zogmate le modèle qui détoure la personne devant sa webcam.

  pip install tflite numpy
  tools/gen-webcam.py

Le modèle est « Selfie Segmenter (landscape) » de MediaPipe (Google, Apache 2.0).
Il n'utilise que dix opérations simples : `camera/cutout.rs` les calcule
lui-même, plutôt que d'ajouter une bibliothèque de 14 Mo. Ce script écrit donc les
étapes dans l'ordre, chacune suivie de ses poids (nombres à virgule sur 16 bits) :

  « ZCAM », nombre de cases, nombre d'étapes, puis pour chaque étape
  opération, case de sortie, case d'entrée, deuxième entrée, taille du filtre,
  pas, canaux en entrée, canaux en sortie ; poids, puis biais.

Une case est une image intermédiaire. Elle resservira dès que plus personne ne la
lit : la mémoire reste petite.
"""
import sys, urllib.request
from pathlib import Path

import numpy as np
import tflite

URL = "https://storage.googleapis.com/mediapipe-models/image_segmenter/selfie_segmenter_landscape/float16/latest/selfie_segmenter_landscape.tflite"
OUT = Path(__file__).parent.parent / "crates/zogmate-client/assets/webcam/detourage.bin"
CONV, DEPTH, UNPOOL, HSWISH, RELU, SIGMOID, MEAN, MUL, ADD, DOUBLE = range(10)
B = tflite.BuiltinOperator
PLAIN = {B.HARD_SWISH: HSWISH, B.RELU: RELU, B.LOGISTIC: SIGMOID, B.MEAN: MEAN, B.MUL: MUL, B.ADD: ADD, B.RESIZE_BILINEAR: DOUBLE}


def main():
    raw = Path(sys.argv[1]).read_bytes() if len(sys.argv) > 1 else urllib.request.urlopen(URL).read()
    model = tflite.Model.GetRootAsModel(raw, 0)
    graph = model.Subgraphs(0)
    shape = lambda t: graph.Tensors(t).ShapeAsNumpy().tolist()
    half, steps = {}, []
    for i in range(graph.OperatorsLength()):
        op = graph.Operators(i)
        code = model.OperatorCodes(op.OpcodeIndex())
        kind = max(code.BuiltinCode(), code.DeprecatedBuiltinCode())
        ins, out = op.InputsAsNumpy().tolist(), int(op.OutputsAsNumpy()[0])
        if kind == B.DEQUANTIZE:
            half[out] = np.frombuffer(model.Buffers(graph.Tensors(ins[0]).Buffer()).DataAsNumpy().tobytes(), "<f2")
            continue
        weights, k, stride = [], 0, 1
        if kind in (B.CONV_2D, B.DEPTHWISE_CONV_2D):
            opts = tflite.Conv2DOptions() if kind == B.CONV_2D else tflite.DepthwiseConv2DOptions()
            opts.Init(op.BuiltinOptions().Bytes, op.BuiltinOptions().Pos)
            assert opts.FusedActivationFunction() == 0 and opts.DilationHFactor() == 1
            dims = shape(ins[1])
            k, stride = dims[1], opts.StrideH()
            assert opts.Padding() == 0 or k == 1
            w = half[ins[1]].reshape(dims)
            # Filtre, entrée, sortie : la sortie se calcule par paquets.
            weights = [w.transpose(1, 2, 3, 0) if kind == B.CONV_2D else w, half[ins[2]]]
            kind = CONV if kind == B.CONV_2D else DEPTH
        elif kind == B.CUSTOM:
            assert code.CustomCode() == b"Convolution2DTransposeBias"
            kind, k, stride, weights = UNPOOL, 2, 2, [half[ins[1]], half[ins[2]]]
        else:
            kind = PLAIN[kind]
        second = ins[1] if kind in (MUL, ADD) else ins[0]
        steps.append((kind, out, ins[0], second, k, stride, shape(ins[0])[3], shape(out)[3], weights))

    last = {}
    for n, s in enumerate(steps):
        last[s[2]] = last[s[3]] = n
    last[steps[-1][1]] = len(steps)
    place, free, count = {int(graph.Inputs(0)): 0}, [], 1
    data = bytearray()
    for n, (kind, out, a, b, k, stride, cin, cout, weights) in enumerate(steps):
        # Jamais une case encore lue par cette étape.
        if free:
            place[out] = free.pop()
        else:
            place[out], count = count, count + 1
        data += bytes([kind, place[out], place[a], place[b], k, stride]) + np.array([cin, cout], "<u2").tobytes()
        for w in weights:
            data += np.ascontiguousarray(w).astype("<f2").tobytes()
        free += [place[t] for t in {a, b} if last[t] == n]
    OUT.parent.mkdir(parents=True, exist_ok=True)
    OUT.write_bytes(b"ZCAM" + bytes([count, len(steps)]) + data)
    print(f"{OUT.name} : {len(steps)} étapes, {count} cases, {OUT.stat().st_size} octets")


main()
