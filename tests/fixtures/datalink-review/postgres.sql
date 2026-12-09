CREATE ROLE stats_reader LOGIN PASSWORD 'statspg-fixture-reader';

CREATE TABLE cell_a_raw (
    "Rec#" BIGINT NOT NULL,
    "Channel" TEXT NOT NULL,
    "DPT" TIMESTAMP NOT NULL,
    "Test Time" TEXT NOT NULL,
    "Current (A)" NUMERIC(10, 3) NOT NULL,
    "Voltage (V)" NUMERIC(10, 3) NOT NULL
);

INSERT INTO cell_a_raw
SELECT
    sample,
    'Channel ' || channel,
    TIMESTAMP '2026-01-01 00:00:00' + sample * INTERVAL '1 second',
    ':0:' || to_char(TIME '00:00:00' + sample * INTERVAL '1 second', 'HH24:MI:SS'),
    channel * 0.25,
    3.2 + (sample % 100) * 0.005
FROM generate_series(1, 4) AS channel
CROSS JOIN generate_series(1, 2500) AS sample;

GRANT CONNECT ON DATABASE statspg_review TO stats_reader;
GRANT USAGE ON SCHEMA public TO stats_reader;
GRANT SELECT ON cell_a_raw TO stats_reader;

-- Synthetic electronics manufacturing data. Fixed formulas make a fresh
-- database reproduce the same join cardinalities, missing values and outliers.
BEGIN;

CREATE SCHEMA operations;
CREATE SCHEMA quality;
CREATE SCHEMA supply;
CREATE SCHEMA fulfillment;

CREATE TABLE operations.products AS
SELECT id AS product_id, 'SKU-' || lpad(id::text, 4, '0') AS sku,
       (ARRAY['Enclosure', 'Display', 'Battery', 'Mainboard'])[1 + (id - 1) % 4] AS family,
       19.50 + (id % 150) * 1.25 AS unit_cost,
       DATE '2023-01-01' + id % 700 AS introduced_on
FROM generate_series(1, 1200) AS id;
ALTER TABLE operations.products ADD PRIMARY KEY (product_id);

CREATE TABLE operations.work_centers AS
SELECT id AS center_id, 1 + (id - 1) / 30 AS plant_id,
       'Line ' || id AS center_name,
       (ARRAY['Assembly', 'Machining', 'Test'])[1 + (id - 1) % 3] AS process
FROM generate_series(1, 240) AS id;
ALTER TABLE operations.work_centers ADD PRIMARY KEY (center_id);

CREATE TABLE operations.operators AS
SELECT id AS operator_id, 1 + (id - 1) % 8 AS plant_id,
       'Operator ' || id AS display_name,
       DATE '2017-01-01' + id % 2700 AS trained_on
FROM generate_series(1, 2400) AS id;
ALTER TABLE operations.operators ADD PRIMARY KEY (operator_id);

CREATE TABLE operations.production_lots AS
SELECT id AS lot_id, 1 + (id * 37) % 1200 AS product_id,
       1 + (id * 71) % 240 AS center_id,
       1 + (id * 71 % 240) / 30 + 8 * (id * 107 % 300) AS operator_id,
       TIMESTAMP '2024-01-01' + (id - 1) * INTERVAL '10 minutes' AS started_at,
       50 + (id * 13) % 451 AS planned_units,
       (ARRAY['day', 'swing', 'night'])[1 + (id - 1) / 48 % 3] AS shift
FROM generate_series(1, 120000) AS id;
ALTER TABLE operations.production_lots
    ADD PRIMARY KEY (lot_id),
    ADD FOREIGN KEY (product_id) REFERENCES operations.products,
    ADD FOREIGN KEY (center_id) REFERENCES operations.work_centers,
    ADD FOREIGN KEY (operator_id) REFERENCES operations.operators;
CREATE INDEX ON operations.production_lots (started_at);
CREATE INDEX ON operations.production_lots (product_id);

CREATE TABLE operations.lot_output AS
SELECT lot_id, started_at + INTERVAL '55 minutes' AS completed_at,
       planned_units - lot_id % 11 AS produced_units,
       CASE WHEN lot_id % 41 = 0 THEN 9 + lot_id % 13 ELSE lot_id % 4 END AS scrap_units
FROM operations.production_lots
WHERE lot_id % 37 <> 0;
ALTER TABLE operations.lot_output ADD PRIMARY KEY (lot_id),
    ADD FOREIGN KEY (lot_id) REFERENCES operations.production_lots;

CREATE TABLE operations.downtime_events AS
SELECT lot_id AS event_id, center_id, lot_id,
       started_at + INTERVAL '15 minutes' AS started_at,
       3 + lot_id % 57 AS duration_minutes,
       (ARRAY['changeover', 'maintenance', 'material shortage', 'sensor fault'])[1 + lot_id % 4] AS reason
FROM operations.production_lots WHERE lot_id % 5 = 0;
ALTER TABLE operations.downtime_events ADD PRIMARY KEY (event_id),
    ADD FOREIGN KEY (lot_id) REFERENCES operations.production_lots;

CREATE TABLE operations.maintenance_actions AS
SELECT event_id AS action_id, event_id, center_id,
       started_at + duration_minutes * INTERVAL '1 minute' AS resolved_at,
       30.00 + 2.75 * (event_id % 800) AS repair_cost
FROM operations.downtime_events WHERE reason IN ('maintenance', 'sensor fault');
ALTER TABLE operations.maintenance_actions ADD PRIMARY KEY (action_id),
    ADD FOREIGN KEY (event_id) REFERENCES operations.downtime_events;

CREATE TABLE operations.machine_telemetry AS
SELECT lot_id, sample_no, center_id,
       started_at + sample_no * INTERVAL '30 seconds' AS sampled_at,
       round((25 + 1.8 * sin(lot_id * 0.13 + sample_no) + center_id % 6
             + CASE WHEN center_id = 12 AND started_at >= TIMESTAMP '2025-04-01' THEN 7 ELSE 0 END)::numeric, 3)
           AS temperature_c,
       CASE WHEN (lot_id + sample_no) % 257 <> 0
            THEN round((0.2 + abs(sin(lot_id + sample_no)) * 0.75)::numeric, 4) END AS vibration_mm_s
FROM operations.production_lots CROSS JOIN generate_series(1, 16) AS sample_no;
ALTER TABLE operations.machine_telemetry ADD PRIMARY KEY (lot_id, sample_no),
    ADD FOREIGN KEY (lot_id) REFERENCES operations.production_lots;

CREATE TABLE quality.inspection_specs AS
SELECT product_id, feature_no, 'Dimension ' || feature_no AS feature_name,
       'mm' AS unit, (10 + product_id % 20 + feature_no)::numeric(8, 3) AS nominal,
       0.150::numeric(8, 3) AS tolerance
FROM operations.products CROSS JOIN generate_series(1, 4) AS feature_no;
ALTER TABLE quality.inspection_specs ADD PRIMARY KEY (product_id, feature_no),
    ADD FOREIGN KEY (product_id) REFERENCES operations.products;

CREATE TABLE quality.inspections AS
SELECT lot_id AS inspection_id, lot_id, product_id,
       completed_at + INTERVAL '20 minutes' AS inspected_at,
       CASE WHEN lot_id % 59 = 0 THEN 'reinspection' ELSE 'routine' END AS inspection_type
FROM operations.lot_output JOIN operations.production_lots USING (lot_id)
WHERE lot_id % 7 <> 0;
ALTER TABLE quality.inspections ADD PRIMARY KEY (inspection_id),
    ADD FOREIGN KEY (lot_id) REFERENCES operations.production_lots;

CREATE TABLE quality.measurements AS
SELECT inspection_id, product_id, feature_no, sample_no,
       CASE WHEN (inspection_id + feature_no + sample_no) % 173 <> 0 THEN
           round((nominal + 0.055 * sin(inspection_id * 0.23 + sample_no * 1.31 + feature_no)
                  + CASE WHEN inspection_id % 41 = 0 THEN 0.18 ELSE 0 END)::numeric, 4)
       END AS measured_mm
FROM quality.inspections JOIN quality.inspection_specs USING (product_id)
CROSS JOIN generate_series(1, 5) AS sample_no;
ALTER TABLE quality.measurements ADD PRIMARY KEY (inspection_id, feature_no, sample_no),
    ADD FOREIGN KEY (inspection_id) REFERENCES quality.inspections,
    ADD FOREIGN KEY (product_id, feature_no) REFERENCES quality.inspection_specs;

CREATE TABLE quality.defect_events AS
SELECT inspection_id AS defect_id, inspection_id, inspected_at AS detected_at,
       (ARRAY['oversize', 'scratch', 'alignment', 'electrical'])[1 + inspection_id % 4] AS defect_code,
       CASE WHEN inspection_id % 17 = 0 THEN 'critical' ELSE 'major' END AS severity,
       1 + inspection_id % 9 AS affected_units
FROM quality.inspections WHERE inspection_id % 11 = 0 OR inspection_id % 41 = 0;
ALTER TABLE quality.defect_events ADD PRIMARY KEY (defect_id),
    ADD FOREIGN KEY (inspection_id) REFERENCES quality.inspections;

CREATE TABLE quality.corrective_actions AS
SELECT defect_id AS action_id, defect_id, detected_at + INTERVAL '12 hours' AS opened_at,
       CASE WHEN defect_id % 13 <> 0 THEN detected_at + (1 + defect_id % 7) * INTERVAL '1 day' END AS closed_at,
       CASE WHEN defect_id % 3 = 0 THEN 'process adjustment' ELSE 'rework' END AS action_type
FROM quality.defect_events WHERE defect_id % 5 <> 0;
ALTER TABLE quality.corrective_actions ADD PRIMARY KEY (action_id),
    ADD FOREIGN KEY (defect_id) REFERENCES quality.defect_events;

CREATE VIEW quality.measurement_results AS
SELECT m.inspection_id, m.product_id, m.feature_no, m.sample_no, m.measured_mm,
       s.nominal - s.tolerance AS lower_spec, s.nominal + s.tolerance AS upper_spec,
       m.measured_mm BETWEEN s.nominal - s.tolerance AND s.nominal + s.tolerance AS in_spec
FROM quality.measurements AS m JOIN quality.inspection_specs AS s USING (product_id, feature_no);

CREATE TABLE supply.suppliers AS
SELECT id AS supplier_id, 'Supplier ' || lpad(id::text, 4, '0') AS supplier_name,
       (ARRAY['US', 'DE', 'VN', 'CN', 'MX', 'MY'])[1 + id % 6] AS country,
       1 + id % 3 AS supplier_tier
FROM generate_series(1, 600) AS id;
ALTER TABLE supply.suppliers ADD PRIMARY KEY (supplier_id);

CREATE TABLE supply.purchase_orders AS
SELECT id AS po_id, 1 + id * 11 % 600 AS supplier_id,
       DATE '2024-01-01' + id / 125 AS ordered_on,
       DATE '2024-01-01' + id / 125 + 5 + id % 31 AS promised_on,
       (ARRAY['USD', 'EUR', 'CNY'])[1 + id % 3] AS currency
FROM generate_series(1, 90000) AS id;
ALTER TABLE supply.purchase_orders ADD PRIMARY KEY (po_id),
    ADD FOREIGN KEY (supplier_id) REFERENCES supply.suppliers;

CREATE TABLE supply.purchase_order_lines AS
SELECT po_id, line_no, 1 + (po_id * 29 + line_no * 97) % 1200 AS product_id,
       30 + (po_id * 19 + line_no * 73) % 2000 AS ordered_units,
       3.50 + ((po_id * 7 + line_no * 11) % 1200) / 10.0 AS unit_price
FROM supply.purchase_orders CROSS JOIN generate_series(1, 3) AS line_no;
ALTER TABLE supply.purchase_order_lines ADD PRIMARY KEY (po_id, line_no),
    ADD FOREIGN KEY (po_id) REFERENCES supply.purchase_orders,
    ADD FOREIGN KEY (product_id) REFERENCES operations.products;

CREATE TABLE supply.receipts AS
SELECT po_id, line_no, product_id, promised_on + po_id % 17 - 5 AS received_on,
       ordered_units - CASE WHEN (po_id + line_no) % 79 = 0 THEN 12 ELSE 0 END AS received_units,
       1 + (po_id * 7 + line_no * 13) % 8 AS plant_id
FROM supply.purchase_order_lines JOIN supply.purchase_orders USING (po_id)
WHERE (po_id + line_no) % 31 <> 0;
ALTER TABLE supply.receipts ADD PRIMARY KEY (po_id, line_no),
    ADD FOREIGN KEY (po_id, line_no) REFERENCES supply.purchase_order_lines;

CREATE TABLE supply.receipt_checks AS
SELECT po_id, line_no, received_on AS checked_on,
       least(received_units, 32) AS checked_units,
       CASE WHEN (po_id + line_no) % 67 = 0 THEN 2 ELSE 0 END AS rejected_units
FROM supply.receipts WHERE (po_id + line_no) % 3 = 0;
ALTER TABLE supply.receipt_checks ADD PRIMARY KEY (po_id, line_no),
    ADD FOREIGN KEY (po_id, line_no) REFERENCES supply.receipts;

CREATE TABLE supply.inventory_movements AS
SELECT 'receipt'::text AS movement_type, po_id * 10 + line_no AS movement_id,
       product_id, plant_id, received_on AS movement_date, received_units AS quantity_delta
FROM supply.receipts
UNION ALL
SELECT 'production', lot_id, product_id, plant_id, completed_at::date, produced_units - scrap_units
FROM operations.lot_output JOIN operations.production_lots USING (lot_id)
JOIN operations.work_centers USING (center_id);
ALTER TABLE supply.inventory_movements ADD PRIMARY KEY (movement_type, movement_id);
CREATE INDEX ON supply.inventory_movements (product_id, movement_date);

CREATE TABLE fulfillment.customers AS
SELECT id AS customer_id, 'Customer ' || lpad(id::text, 5, '0') AS customer_name,
       (ARRAY['Americas', 'Europe', 'Asia Pacific'])[1 + id % 3] AS region,
       (ARRAY['Retail', 'Distributor', 'Enterprise', 'Direct'])[1 + id % 4] AS segment
FROM generate_series(1, 16000) AS id;
ALTER TABLE fulfillment.customers ADD PRIMARY KEY (customer_id);

CREATE TABLE fulfillment.sales_orders AS
SELECT id AS order_id, 1 + (id * 157) % 16000 AS customer_id,
       DATE '2024-02-01' + id / 225 AS ordered_on,
       DATE '2024-02-01' + id / 225 + 3 + id % 12 AS requested_on,
       CASE WHEN id % 12 = 0 THEN 'expedited' ELSE 'standard' END AS priority
FROM generate_series(1, 160000) AS id;
ALTER TABLE fulfillment.sales_orders ADD PRIMARY KEY (order_id),
    ADD FOREIGN KEY (customer_id) REFERENCES fulfillment.customers;

CREATE TABLE fulfillment.sales_order_lines AS
SELECT order_id, line_no, 1 + (order_id * 31 + line_no * 97) % 1200 AS product_id,
       1 + (order_id * 7 + line_no * 11) % 120 AS ordered_units,
       49.00 + ((order_id * 5 + line_no * 19) % 2500) / 10.0 AS unit_price
FROM fulfillment.sales_orders CROSS JOIN generate_series(1, 3) AS line_no;
ALTER TABLE fulfillment.sales_order_lines ADD PRIMARY KEY (order_id, line_no),
    ADD FOREIGN KEY (order_id) REFERENCES fulfillment.sales_orders,
    ADD FOREIGN KEY (product_id) REFERENCES operations.products;

CREATE TABLE fulfillment.shipments AS
SELECT order_id AS shipment_id, order_id, requested_on + order_id % 11 - 5 AS shipped_on,
       requested_on + order_id % 11 - 3 + order_id % 4 AS delivered_on,
       (ARRAY['air', 'ground', 'ocean'])[1 + order_id % 3] AS shipping_method
FROM fulfillment.sales_orders WHERE order_id % 23 <> 0;
ALTER TABLE fulfillment.shipments ADD PRIMARY KEY (shipment_id),
    ADD FOREIGN KEY (order_id) REFERENCES fulfillment.sales_orders;

CREATE TABLE fulfillment.shipment_lines AS
SELECT shipment_id, order_id, line_no, product_id, ordered_units AS shipped_units
FROM fulfillment.shipments JOIN fulfillment.sales_order_lines USING (order_id)
WHERE (order_id + line_no) % 83 <> 0;
ALTER TABLE fulfillment.shipment_lines ADD PRIMARY KEY (shipment_id, line_no),
    ADD FOREIGN KEY (shipment_id) REFERENCES fulfillment.shipments,
    ADD FOREIGN KEY (order_id, line_no) REFERENCES fulfillment.sales_order_lines;

CREATE TABLE fulfillment.returns AS
SELECT shipment_id, line_no, delivered_on + 1 + (order_id % 45) AS returned_on,
       least(shipped_units, 1 + order_id % 4) AS returned_units,
       (ARRAY['damaged', 'wrong item', 'customer preference', 'quality'])[1 + order_id % 4] AS reason
FROM fulfillment.shipment_lines JOIN fulfillment.shipments USING (shipment_id, order_id)
WHERE (order_id + line_no) % 43 = 0;
ALTER TABLE fulfillment.returns ADD PRIMARY KEY (shipment_id, line_no),
    ADD FOREIGN KEY (shipment_id, line_no) REFERENCES fulfillment.shipment_lines;

GRANT USAGE ON SCHEMA operations, quality, supply, fulfillment TO stats_reader;
GRANT SELECT ON ALL TABLES IN SCHEMA operations, quality, supply, fulfillment TO stats_reader;

ANALYZE;
COMMIT;

CREATE TABLE cell_metadata (
    "Rec#" BIGINT NOT NULL,
    "Channel" TEXT NOT NULL,
    "Batch" TEXT NOT NULL,
    PRIMARY KEY ("Rec#", "Channel")
);
INSERT INTO cell_metadata VALUES (1, 'Channel 1', 'A'), (2, 'Channel 2', 'B');
GRANT SELECT ON cell_metadata TO stats_reader;

-- Small, synthetic join cases with known unmatched rows and compound keys.
CREATE TABLE cells (cell_id BIGINT PRIMARY KEY, serial TEXT NOT NULL);
CREATE TABLE cells_meta (cell_id BIGINT PRIMARY KEY REFERENCES cells, batch TEXT NOT NULL);
INSERT INTO cells VALUES (1, 'CELL-001'), (2, 'CELL-002'), (3, 'CELL-003');
INSERT INTO cells_meta VALUES (1, 'A'), (2, 'B');

CREATE TABLE cycler_test_data (
    cell_id BIGINT NOT NULL REFERENCES cells,
    cycle_no INTEGER NOT NULL,
    sample_no INTEGER NOT NULL,
    voltage NUMERIC NOT NULL,
    PRIMARY KEY (cell_id, cycle_no, sample_no)
);
CREATE TABLE cycler_test_data_cycle_stats (
    cell_id BIGINT NOT NULL REFERENCES cells,
    cycle_no INTEGER NOT NULL,
    capacity NUMERIC NOT NULL,
    PRIMARY KEY (cell_id, cycle_no)
);
INSERT INTO cycler_test_data VALUES
    (1, 1, 1, 3.7), (1, 1, 2, 3.8), (1, 2, 1, 3.9), (2, 1, 1, 3.6);
INSERT INTO cycler_test_data_cycle_stats VALUES (1, 1, 98), (1, 2, 96), (2, 2, 90);
GRANT SELECT ON cells, cells_meta, cycler_test_data, cycler_test_data_cycle_stats TO stats_reader;

DO $$
BEGIN
    IF (SELECT count(*) FROM cells INNER JOIN cells_meta USING (cell_id)) <> 2
       OR (SELECT count(*) FROM cells LEFT JOIN cells_meta USING (cell_id)) <> 3
       OR (SELECT count(*) FROM cycler_test_data INNER JOIN cycler_test_data_cycle_stats USING (cell_id, cycle_no)) <> 3
       OR (SELECT count(*) FROM cycler_test_data LEFT JOIN cycler_test_data_cycle_stats USING (cell_id, cycle_no)) <> 4
       OR (SELECT count(*) FROM cycler_test_data INNER JOIN cycler_test_data_cycle_stats USING (cell_id, cycle_no) WHERE capacity >= 97) <> 2
    THEN
        RAISE EXCEPTION 'DataLink synthetic join fixture cardinalities changed';
    END IF;
END;
$$;
