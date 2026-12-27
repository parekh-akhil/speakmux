# Licences of the speech library

A release with local speech links the ready-made library of
[sherpa-onnx](https://github.com/k2-fsa/sherpa-onnx) 2.0.4, whose archive holds
no licence texts. They are here, copied unchanged from the version of each part
that the build files of sherpa-onnx 2.0.4 name.

`cargo xtask licences` puts them, with those of every Rust crate and npm
package a release ships, into the file `THIRD-PARTY-LICENCES.txt` of each
download. When the version of sherpa-onnx changes, read the files in its
`cmake/` folder again and renew the texts here.

| File | Part | Version |
| --- | --- | --- |
| `sherpa-onnx.txt` | sherpa-onnx, Apache-2.0 | 2.0.4 |
| `onnxruntime.txt`, `onnxruntime-third-party.txt` | ONNX Runtime, MIT, and what it is made of | 1.28.2 |
| `eigen.txt` | Eigen, MPL-2.0. Its source is at <https://gitlab.com/libeigen/eigen> | 5.0.1 |
| `hclust-cpp.txt` | hclust-cpp, BSD-2-Clause | 2026-02-25 |
| `kaldi-decoder.txt` | kaldi-decoder, Apache-2.0 | 0.6.5 |
| `kaldi-hmm-gmm.txt` | kaldi-hmm-gmm, Apache-2.0 | 1.4.0 |
| `kaldi-native-fbank.txt` | kaldi-native-fbank, Apache-2.0 | 1.23.3 |
| `kaldi-native-io.txt` | kaldi-native-io, Apache-2.0 | 1.23.2 |
| `kaldifst.txt` | kaldifst, Apache-2.0 | 1.9.2 |
| `kissfft.txt` | KISS FFT, BSD-3-Clause | febd4ca |
| `nlohmann-json.txt` | JSON for Modern C++, MIT | 3.12.0 |
| `openfst.txt` | OpenFst, Apache-2.0 | 1.8.5 |
| `portaudio.txt` | PortAudio, MIT | 19.7.0 |
| `simple-sentencepiece.txt` | simple-sentencepiece, Apache-2.0 | 0.7 |
| `utf8proc.txt` | utf8proc, MIT and Unicode | 2.12.0 |
