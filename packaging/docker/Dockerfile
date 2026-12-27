# The image of a release: the program of its Linux archive on Debian. Nothing
# is built here. packaging/docker/build.sh unpacks the archives into this
# folder and builds it.
FROM --platform=$BUILDPLATFORM debian:13-slim AS files
RUN apt-get update \
  && apt-get install --yes --no-install-recommends ca-certificates \
  && mkdir /settings
COPY config.toml /settings/config.toml

FROM debian:13-slim
ARG TARGETARCH
LABEL org.opencontainers.image.title="speakmux" \
  org.opencontainers.image.description="Self-hosted, OpenAI-compatible gateway for speech-to-text (STT) and text-to-speech (TTS), with fallback between cloud and local engines" \
  org.opencontainers.image.source="https://github.com/parekh-akhil/speakmux" \
  org.opencontainers.image.documentation="https://github.com/parekh-akhil/speakmux/blob/main/docs/docker.md" \
  org.opencontainers.image.licenses="Apache-2.0"
# To check the certificates of the providers.
COPY --from=files /etc/ssl/certs/ca-certificates.crt /etc/ssl/certs/ca-certificates.crt
COPY $TARGETARCH/LICENSE $TARGETARCH/THIRD-PARTY-LICENCES.txt /usr/share/doc/speakmux/
COPY $TARGETARCH/speakmux /usr/local/bin/speakmux
# Docker fills a new volume with what the image has in its place, so a first
# start finds these settings. They belong to the user speakmux runs as.
COPY --from=files --chown=10001:10001 /settings /data
ENV SPEAKMUX_HOME=/data
# So that usage counts, for who turns them on, can say that this is the image.
ENV SPEAKMUX_IMAGE=docker
USER 10001:10001
VOLUME /data
EXPOSE 8080
HEALTHCHECK --interval=30s --timeout=5s --start-period=10s \
  CMD speakmux status > /dev/null || exit 1
ENTRYPOINT ["speakmux"]
CMD ["serve"]
