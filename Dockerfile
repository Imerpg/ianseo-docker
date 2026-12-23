FROM php:8.3-apache-bookworm

COPY --from=mlocati/php-extension-installer:2 /usr/bin/install-php-extensions /usr/local/bin/

# Install runtime dependencies and clean apt cache
# hadolint ignore=DL3008
RUN apt-get update && apt-get install -y --no-install-recommends \
    unzip \
    curl \
    jq \
    default-mysql-client \
    && rm -rf /var/lib/apt/lists/*

# Install required PHP extensions (including Imagick & OPcache) without keeping -dev packages
RUN install-php-extensions \
    intl \
    gd \
    mysqli \
    pdo_mysql \
    zip \
    gettext \
    imagick \
    opcache

# Use PHP production baseline + Ianseo overrides
RUN cp "$PHP_INI_DIR/php.ini-production" "$PHP_INI_DIR/php.ini"
COPY web/php.ini /usr/local/etc/php/conf.d/99-ianseo.ini

# Configure Apache (enable headers, deflate, expires and load config after security.conf)
COPY web/ianseo.conf /etc/apache2/conf-available/z-ianseo.conf
RUN a2enmod headers deflate expires && a2enconf z-ianseo

# Entrypoint script
COPY web/web_prep.sh /usr/local/bin/web_prep.sh
RUN sed -i 's/\r$//' /usr/local/bin/web_prep.sh \
    && chmod +x /usr/local/bin/web_prep.sh

ENTRYPOINT ["/usr/local/bin/web_prep.sh"]
